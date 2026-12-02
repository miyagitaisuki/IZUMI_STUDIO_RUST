from server import DialogueRequest


def test_dialogue_request_keeps_timing_overrides():
    req = DialogueRequest(script="[1] はい。", timing={"same_speaker_gap_ms": 1300, "turn_gap_ms": 1800})
    assert (req.timing.same_speaker_gap_ms, req.timing.turn_gap_ms) == (1300, 1800)
    assert req.timing.lead_in_ms == 2000
