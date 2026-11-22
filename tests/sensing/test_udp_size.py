"""macOS caps a UDP datagram at net.inet.udp.maxdgram = 9216 bytes unless the socket's send
buffer is larger (measured on the user's Mac, 2026-11-22: 9300 bytes "Message too long",
60000 bytes sent after SO_SNDBUF 65536). Previews (often over 9 KB) vanished after the first
dark frames; multi-person pose JSON can pass 9 KB too."""
import socket
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'sensing'))
from core import PoseSender, PreviewSender  # noqa: E402


def test_senders_reserve_a_send_buffer_for_large_datagrams(monkeypatch):
    # Linux's default buffer is already large, so check that the request is made explicitly.
    requested = []
    real = socket.socket

    class Recording(real):
        def setsockopt(self, level, option, value):
            if (level, option) == (socket.SOL_SOCKET, socket.SO_SNDBUF): requested.append(value)
            return super().setsockopt(level, option, value)
    import core
    monkeypatch.setattr(core.socket, 'socket', Recording)
    for make in (lambda: PoseSender(('127.0.0.1', 9)), lambda: PreviewSender(('127.0.0.1', 9))):
        requested.clear()
        sender = make()
        assert requested and max(requested) >= 65536
        assert sender.socket.getsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF) >= 65536
        sender.close()


def test_a_failed_preview_send_is_counted_and_reported_once(capsys):
    sender = PreviewSender(('127.0.0.1', 9), interval_s=0, clock=iter(range(100)).__next__)

    class Broken:
        def sendto(self, *a): raise OSError(40, 'Message too long')
        def close(self): pass
    sender.socket = Broken()
    frame = np.zeros((1080, 1920, 3), np.uint8)
    assert sender.maybe_send(0, frame, []) is False
    assert sender.maybe_send(0, frame, []) is False
    assert sender.errors == 2
    err = capsys.readouterr().err
    assert err.count('preview') == 1 and 'Message too long' in err
