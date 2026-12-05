//! [`PyValue`]: giá trị JSON nhìn bằng mắt Python.

use std::fmt;

use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::timepoint::TimePoint;

/// Một giá trị Python dựng được từ JSON (hoặc từ mã hoá `$tuple` của `recorder.py`).
///
/// So sánh `==` (dẫn xuất) là so **cấu trúc chặt**: `Int(1) != Float(1.0)`, list khác tuple, thứ tự khóa dict
/// có ý nghĩa. So kiểu Python (`1 == 1.0 == True`) dùng [`PyValue::py_eq`].
#[derive(Debug, Clone, PartialEq, Default)]
pub enum PyValue {
    /// `None` (JSON `null`).
    #[default]
    None,
    /// `bool`.
    Bool(bool),
    /// `int` vừa `i64` (số lớn hơn bị từ chối khi parse, quyết định D7).
    Int(i64),
    /// `float` (JSON có dấu chấm hoặc số mũ).
    Float(f64),
    /// `str`.
    Str(String),
    /// `list`.
    List(Vec<PyValue>),
    /// `tuple` (JSON mã hoá `{"$tuple": [...]}`, xem [`PyValue::untag`]).
    Tuple(Vec<PyValue>),
    /// `dict` khóa chuỗi, giữ thứ tự chèn.
    Dict(PyDict),
    /// `timelock.TimePoint` (D6; JSON mã hoá `{"$timepoint": {...}}`, xem [`PyValue::untag`]).
    TimePoint(Box<TimePoint>),
}

/// `dict` của Python với khóa chuỗi: giữ thứ tự chèn, gán lại khóa cũ thì giữ vị trí cũ.
///
/// Tra khóa O(n): dict trong `visuals.json` nhỏ (vài chục khóa), đổi lại không cần thêm crate.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PyDict {
    items: Vec<(String, PyValue)>,
}

impl PyDict {
    /// Dict rỗng.
    pub fn new() -> Self {
        Self::default()
    }

    /// Dict rỗng có sẵn chỗ cho `n` khóa.
    pub fn with_capacity(n: usize) -> Self {
        Self {
            items: Vec::with_capacity(n),
        }
    }

    /// `d.get(key)`.
    pub fn get(&self, key: &str) -> Option<&PyValue> {
        self.items.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// `d[key]` để sửa tại chỗ (giữ vị trí khóa).
    pub fn get_mut(&mut self, key: &str) -> Option<&mut PyValue> {
        self.items
            .iter_mut()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// `key in d`.
    pub fn contains_key(&self, key: &str) -> bool {
        self.items.iter().any(|(k, _)| k == key)
    }

    /// `d[key] = value`: khóa đã có thì thay giá trị tại chỗ (giữ vị trí), chưa có thì thêm cuối.
    pub fn insert(&mut self, key: impl Into<String>, value: PyValue) {
        let key = key.into();
        match self.items.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = value,
            None => self.items.push((key, value)),
        }
    }

    /// `del d[key]`; trả giá trị cũ nếu có.
    pub fn remove(&mut self, key: &str) -> Option<PyValue> {
        let idx = self.items.iter().position(|(k, _)| k == key)?;
        Some(self.items.remove(idx).1)
    }

    /// `d.update(other)` (lấy quyền sở hữu `other`, không sao chép).
    pub fn update(&mut self, other: PyDict) {
        for (k, v) in other.items {
            self.insert(k, v);
        }
    }

    /// Duyệt `(khóa, giá trị)` theo thứ tự chèn.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &PyValue)> {
        self.items.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// Duyệt khóa theo thứ tự chèn.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.items.iter().map(|(k, _)| k.as_str())
    }

    /// `len(d)`.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// `not d`.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl<K: Into<String>> FromIterator<(K, PyValue)> for PyDict {
    fn from_iter<I: IntoIterator<Item = (K, PyValue)>>(iter: I) -> Self {
        let mut d = PyDict::new();
        for (k, v) in iter {
            d.insert(k, v);
        }
        d
    }
}

impl From<&str> for PyValue {
    fn from(s: &str) -> Self {
        PyValue::Str(s.to_owned())
    }
}

impl From<String> for PyValue {
    fn from(s: String) -> Self {
        PyValue::Str(s)
    }
}

impl From<bool> for PyValue {
    fn from(b: bool) -> Self {
        PyValue::Bool(b)
    }
}

impl From<i64> for PyValue {
    fn from(n: i64) -> Self {
        PyValue::Int(n)
    }
}

impl From<f64> for PyValue {
    fn from(x: f64) -> Self {
        PyValue::Float(x)
    }
}

impl From<PyDict> for PyValue {
    fn from(d: PyDict) -> Self {
        PyValue::Dict(d)
    }
}

impl PyValue {
    /// Parse JSON giữ thứ tự khóa và dạng chữ số (`1` là `Int`, `1.0` là `Float`). Không giải `$tuple`.
    ///
    /// # Errors
    ///
    /// JSON sai cú pháp, hoặc số nguyên vượt `i64` (quyết định D7).
    pub fn from_json_str(text: &str) -> Result<Self, serde_json::Error> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        serde_json::from_str(text)
    }

    /// Giải mã hoá `recorder.py`: dict đúng một khóa `$tuple` chứa list thành [`PyValue::Tuple`] (đệ quy);
    /// dict đúng một khóa `$timepoint` chứa dict trường hợp lệ thành [`PyValue::TimePoint`] (trường sai thì giữ
    /// nguyên dict).
    pub fn untag(self) -> Self {
        match self {
            PyValue::List(items) => PyValue::List(items.into_iter().map(Self::untag).collect()),
            PyValue::Tuple(items) => PyValue::Tuple(items.into_iter().map(Self::untag).collect()),
            PyValue::Dict(d) => {
                if d.len() == 1 && d.contains_key("$tuple") {
                    let mut d = d;
                    if let Some(PyValue::List(items)) = d.remove("$tuple") {
                        return PyValue::Tuple(items.into_iter().map(Self::untag).collect());
                    }
                    return PyValue::Dict(d);
                }
                if d.len() == 1 {
                    if let Some(PyValue::Dict(fields)) = d.get("$timepoint") {
                        if let Ok(tp) = TimePoint::from_py(fields) {
                            return PyValue::TimePoint(Box::new(tp));
                        }
                    }
                }
                PyValue::Dict(d.items.into_iter().map(|(k, v)| (k, v.untag())).collect())
            }
            other => other,
        }
    }

    /// Tên kiểu Python (`type(x).__name__`), dùng trong thông điệp lỗi.
    pub fn type_name(&self) -> &'static str {
        match self {
            PyValue::None => "NoneType",
            PyValue::Bool(_) => "bool",
            PyValue::Int(_) => "int",
            PyValue::Float(_) => "float",
            PyValue::Str(_) => "str",
            PyValue::List(_) => "list",
            PyValue::Tuple(_) => "tuple",
            PyValue::Dict(_) => "dict",
            PyValue::TimePoint(_) => "TimePoint",
        }
    }

    /// `bool(x)`: `None`, `False`, `0`, `0.0`, chuỗi/list/tuple/dict rỗng là sai.
    pub fn truthy(&self) -> bool {
        match self {
            PyValue::None => false,
            PyValue::Bool(b) => *b,
            PyValue::Int(n) => *n != 0,
            PyValue::Float(x) => *x != 0.0,
            PyValue::Str(s) => !s.is_empty(),
            PyValue::List(v) | PyValue::Tuple(v) => !v.is_empty(),
            PyValue::Dict(d) => !d.is_empty(),
            // Dataclass không có `__bool__`/`__len__`: luôn đúng.
            PyValue::TimePoint(_) => true,
        }
    }

    /// `x is None`.
    pub fn is_none(&self) -> bool {
        matches!(self, PyValue::None)
    }

    /// Chuỗi bên trong nếu là `str`.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            PyValue::Str(s) => Some(s),
            _ => None,
        }
    }

    /// Dict bên trong nếu là `dict` (`isinstance(x, dict)`).
    pub fn as_dict(&self) -> Option<&PyDict> {
        match self {
            PyValue::Dict(d) => Some(d),
            _ => None,
        }
    }

    /// Phần tử nếu là `list` (`isinstance(x, list)`; tuple không tính).
    pub fn as_list(&self) -> Option<&[PyValue]> {
        match self {
            PyValue::List(v) => Some(v),
            _ => None,
        }
    }

    /// `isinstance(x, int) and not isinstance(x, bool)`.
    pub fn as_int_strict(&self) -> Option<i64> {
        match self {
            PyValue::Int(n) => Some(*n),
            _ => None,
        }
    }

    /// `isinstance(x, int)` (Python coi `bool` là `int`: `True` = 1).
    pub fn as_int_or_bool(&self) -> Option<i64> {
        match self {
            PyValue::Int(n) => Some(*n),
            PyValue::Bool(b) => Some(i64::from(*b)),
            _ => None,
        }
    }

    /// `isinstance(x, (int, float))` (gồm cả `bool`), giá trị dạng `f64` để so sánh.
    pub fn as_number(&self) -> Option<f64> {
        match self {
            // Ép i64 -> f64 mất độ chính xác trên 2^53; ngưỡng so sánh trong vislib đều nhỏ.
            PyValue::Int(n) => Some(*n as f64),
            PyValue::Bool(b) => Some(f64::from(u8::from(*b))),
            PyValue::Float(x) => Some(*x),
            _ => None,
        }
    }

    /// Có băm được không (`hash(x)` không ném `TypeError`): list/dict và tuple chứa chúng thì không.
    pub fn is_hashable(&self) -> bool {
        match self {
            // Dataclass `eq=True` không `frozen` có `__hash__ = None`.
            PyValue::List(_) | PyValue::Dict(_) | PyValue::TimePoint(_) => false,
            PyValue::Tuple(items) => items.iter().all(Self::is_hashable),
            _ => true,
        }
    }

    /// `a == b` theo Python: `True == 1 == 1.0`, list khác tuple, dict so không theo thứ tự.
    pub fn py_eq(&self, other: &PyValue) -> bool {
        use PyValue as V;
        match (self, other) {
            (V::None, V::None) => true,
            (V::Str(a), V::Str(b)) => a == b,
            (V::List(a), V::List(b)) | (V::Tuple(a), V::Tuple(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.py_eq(y))
            }
            (V::Dict(a), V::Dict(b)) => {
                a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| v.py_eq(w)))
            }
            (V::Int(_) | V::Bool(_), V::Int(_) | V::Bool(_)) => {
                self.as_int_or_bool() == other.as_int_or_bool()
            }
            (V::Float(x), V::Float(y)) => x == y,
            (V::TimePoint(a), V::TimePoint(b)) => a == b,
            (V::Float(x), V::Int(_) | V::Bool(_)) => int_eq_float(other.as_int_or_bool(), *x),
            (V::Int(_) | V::Bool(_), V::Float(y)) => int_eq_float(self.as_int_or_bool(), *y),
            _ => false,
        }
    }
}

/// So `int == float` chính xác như Python (không qua ép `i64 -> f64` mất độ chính xác).
fn int_eq_float(n: Option<i64>, x: f64) -> bool {
    let Some(n) = n else { return false };
    if !x.is_finite() || x.fract() != 0.0 || x.abs() > 9.3e18 {
        return false;
    }
    // x nguyên và |x| < 2^63 nên ép sang i128 là chính xác.
    let xi = x as i128;
    xi == i128::from(n)
}

// ---------------------------------------------------------------- serde

impl Serialize for PyValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            PyValue::None => serializer.serialize_unit(),
            PyValue::Bool(b) => serializer.serialize_bool(*b),
            PyValue::Int(n) => serializer.serialize_i64(*n),
            PyValue::Float(x) => serializer.serialize_f64(*x),
            PyValue::Str(s) => serializer.serialize_str(s),
            // `json.dump` ghi tuple như list.
            PyValue::List(items) | PyValue::Tuple(items) => {
                let mut seq = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    seq.serialize_element(item)?;
                }
                seq.end()
            }
            PyValue::Dict(d) => {
                let mut map = serializer.serialize_map(Some(d.len()))?;
                for (k, v) in d.iter() {
                    map.serialize_entry(k, v)?;
                }
                map.end()
            }
            PyValue::TimePoint(tp) => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry("$timepoint", &PyValue::Dict(tp.fields()))?;
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for PyValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(PyValueVisitor)
    }
}

struct PyValueVisitor;

impl<'de> Visitor<'de> for PyValueVisitor {
    type Value = PyValue;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("một giá trị JSON")
    }

    fn visit_unit<E: de::Error>(self) -> Result<PyValue, E> {
        Ok(PyValue::None)
    }

    fn visit_none<E: de::Error>(self) -> Result<PyValue, E> {
        Ok(PyValue::None)
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<PyValue, E> {
        Ok(PyValue::Bool(v))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<PyValue, E> {
        Ok(PyValue::Int(v))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<PyValue, E> {
        i64::try_from(v).map(PyValue::Int).map_err(|_| {
            E::custom(format!(
                "số nguyên {v} vượt i64 (chưa hỗ trợ, quyết định D7)"
            ))
        })
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<PyValue, E> {
        Ok(PyValue::Float(v))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<PyValue, E> {
        Ok(PyValue::Str(v.to_owned()))
    }

    fn visit_string<E: de::Error>(self, v: String) -> Result<PyValue, E> {
        Ok(PyValue::Str(v))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<PyValue, A::Error> {
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0));
        while let Some(item) = seq.next_element()? {
            items.push(item);
        }
        Ok(PyValue::List(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<PyValue, A::Error> {
        // Khóa trùng: giá trị sau thắng, vị trí của lần đầu (giống `json.loads` + dict Python).
        let mut d = PyDict::with_capacity(map.size_hint().unwrap_or(0));
        while let Some((k, v)) = map.next_entry::<String, PyValue>()? {
            d.insert(k, v);
        }
        Ok(PyValue::Dict(d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_keeps_order_and_number_form() {
        let v = PyValue::from_json_str(r#"{"b": 1, "a": 1.0, "b": 2}"#).unwrap();
        let d = v.as_dict().unwrap();
        assert_eq!(d.keys().collect::<Vec<_>>(), vec!["b", "a"]);
        assert_eq!(d.get("b"), Some(&PyValue::Int(2)));
        assert_eq!(d.get("a"), Some(&PyValue::Float(1.0)));
    }

    #[test]
    fn parse_rejects_int_beyond_i64() {
        assert!(PyValue::from_json_str("18446744073709551615").is_err());
    }

    #[test]
    fn untag_turns_tuple_marker_into_tuple() {
        let v = PyValue::from_json_str(r#"[{"$tuple": ["u04", 0.2]}, {"$tuple": 1}]"#)
            .unwrap()
            .untag();
        let PyValue::List(items) = v else { panic!() };
        assert_eq!(
            items[0],
            PyValue::Tuple(vec!["u04".into(), PyValue::Float(0.2)])
        );
        assert!(matches!(items[1], PyValue::Dict(_)));
    }

    #[test]
    fn py_eq_mixes_bool_int_float() {
        assert!(PyValue::Bool(true).py_eq(&PyValue::Int(1)));
        assert!(PyValue::Int(1).py_eq(&PyValue::Float(1.0)));
        assert!(!PyValue::Int(1).py_eq(&PyValue::Str("1".into())));
        assert!(!PyValue::List(vec![]).py_eq(&PyValue::Tuple(vec![])));
        assert!(!PyValue::Int(i64::MAX).py_eq(&PyValue::Float(9.223_372_036_854_776e18)));
    }

    #[test]
    fn serialize_round_trip_keeps_order() {
        let text = r#"{"z":[1,2.5,null,true],"a":{"k":"v"}}"#;
        let v = PyValue::from_json_str(text).unwrap();
        assert_eq!(serde_json::to_string(&v).unwrap(), text);
    }
}
