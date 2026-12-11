"""Khung an toàn của nhân vật trong shot 2.5D. Toán thuần (không bpy) để kiểm được ngoài Blender.

Máy quay nhìn theo +Y, sensor ngang 36 mm; bỏ qua pitch/roll (vài độ, đã nằm trong lề).
Toạ độ khung: x -1..1 từ trái sang phải, y 0..1 từ đáy lên.
"""
SENSOR_WIDTH = 36.0
MAX_HEIGHT = 0.85  # chiều cao tối đa của phần có hình (kể cả phần chìm dưới mép), theo tỉ lệ khung
MAX_TOP = 0.84  # đỉnh đầu không vượt mốc này
MAX_SIDE = 0.97  # mép trái/phải không vượt mốc này


def frame_size(lens, distance, aspect):
    width = distance * SENSOR_WIDTH / lens
    return width, width / aspect


def project(point_x, point_z, depth, pose, aspect):
    """Điểm (x, z) ở độ sâu `depth` -> (x, y) trên khung, `pose` = (cam_x, cam_y, cam_z, lens)."""
    cam_x, cam_y, cam_z, lens = pose
    width, height = frame_size(lens, max(0.1, depth - cam_y), aspect)
    return (point_x - cam_x) / (width / 2), (point_z - cam_z) / height + 0.5


def fit_character(x, z, w, h, depth, bbox, poses, aspect):
    """Trả (hệ số thu nhỏ, độ dời X, độ dời Z) để nhân vật nằm trong khung ở mọi tư thế máy.

    `x`, `z`: tâm cạnh đáy của mặt phẳng; `w`, `h`: kích thước; `bbox` = (trái, đáy, phải, đỉnh)
    của phần không trong suốt, theo tỉ lệ ảnh 0..1 tính từ góc dưới trái. Thu nhỏ thì giữ nguyên
    đỉnh đầu (hạ xuống nếu vượt trần), nhưng không bao giờ nhấc chân lơ lửng khỏi mép đáy.
    """
    left, bottom, right, top = bbox
    sizes = [frame_size(pose[3], max(0.1, depth - pose[1]), aspect) for pose in poses]
    scale = min([1.0] + [MAX_HEIGHT * fh / (h * (top - bottom)) for _, fh in sizes])

    shift_z = float("inf")
    for (_, _, cam_z, _), (_, fh) in zip(poses, sizes):
        base = (z - cam_z) / fh + 0.5
        target_top = min(MAX_TOP, base + h * top / fh)
        floor = max(0.0, base + h * bottom / fh)
        shift_z = min(
            shift_z,
            (target_top - base) * fh - h * top * scale,
            (floor - base) * fh - h * bottom * scale,
        )

    low_shift, high_shift = float("-inf"), float("inf")
    for (cam_x, _, _, _), (fw, _) in zip(poses, sizes):
        low_shift = max(low_shift, cam_x - MAX_SIDE * fw / 2 - (x + (left - 0.5) * w * scale))
        high_shift = min(high_shift, cam_x + MAX_SIDE * fw / 2 - (x + (right - 0.5) * w * scale))
    if low_shift > high_shift:  # rộng hơn khung: canh giữa
        return scale, (low_shift + high_shift) / 2, shift_z
    return scale, min(max(0.0, low_shift), high_shift), shift_z
