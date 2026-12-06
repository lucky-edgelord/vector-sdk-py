import asyncio

import vector
from vector.voice import Camera, VideoStream, VoiceClient


class FakeVideo:
    def __init__(self):
        self.pushed, self.stopped, self.ended, self.frames_sent = [], False, False, 0

    def push(self, picture, format):
        self.pushed.append((len(picture), format))
        return True

    def stop(self):
        self.stopped, self.ended = True, True


class FakeCall:
    def __init__(self):
        self.calls = []

    async def play_video(self, source, screen, loop, audio):
        self.calls.append(("play_video", source, screen, loop, audio))
        return FakeVideo()

    async def start_camera(self, width, height, screen):
        self.calls.append(("start_camera", width, height, screen))
        return FakeVideo()


def test_video_calls_reach_the_native_layer():
    async def run():
        call = FakeCall()
        vc = VoiceClient.__new__(VoiceClient)
        vc._call = call
        video = await vc.play_video("movie.mp4", loop=True)
        assert isinstance(video, VideoStream)
        await vc.share_screen(":99")
        camera = await vc.start_camera(640, 360)
        assert isinstance(camera, Camera)
        assert camera.push(bytearray(640 * 360 * 4)) is True
        camera.stop()
        await camera.wait()
        assert call.calls == [("play_video", "movie.mp4", False, True, None), ("play_video", ":99", True, False, None), ("start_camera", 640, 360, False)]
        assert camera._video.pushed == [(640 * 360 * 4, "rgba")]

    asyncio.run(run())


def test_video_names_are_exported():
    assert vector.VideoStream is VideoStream and vector.Camera is Camera


class FakeAudioCall:
    def __init__(self):
        self.said, self.bitrates, self.left = [], [], 0.0

    def set_bitrate(self, kbps):
        self.bitrates.append(kbps)
        return kbps

    def say(self, pcm):
        self.said.append(("mono", len(pcm)))
        return True

    def say_stereo(self, pcm):
        self.said.append(("stereo", len(pcm)))
        return True

    def queued(self):
        return 0.0

    async def finished(self):
        return True

    def hush(self):
        pass


def test_play_sends_stereo_at_the_requested_bitrate():
    from vector.voice import PCMAudio, STEREO_FRAME_BYTES, FRAME_BYTES

    async def run():
        call = FakeAudioCall()
        vc = VoiceClient.__new__(VoiceClient)
        vc._call, vc._player, vc._paused, vc.source = call, None, asyncio.Event(), None
        vc._paused.set()
        vc.is_connected = lambda: True
        done = asyncio.Event()
        vc.play(PCMAudio(bytes(STEREO_FRAME_BYTES * 30), stereo=True), after=lambda e: done.set(), bitrate=192)
        await asyncio.wait_for(done.wait(), 5)
        assert call.bitrates == [192]
        assert {k for k, _ in call.said} == {"stereo"}
        assert sum(n for _, n in call.said) == STEREO_FRAME_BYTES * 30
        call.said.clear()
        done.clear()
        vc.play(PCMAudio(bytes(FRAME_BYTES * 3)), after=lambda e: done.set())
        await asyncio.wait_for(done.wait(), 5)
        assert call.bitrates == [192, 128]
        assert {k for k, _ in call.said} == {"mono"}

    asyncio.run(run())


def test_visualizer_starts_with_play_and_follows_presets():
    from vector.voice import PCMAudio, STEREO_FRAME_BYTES, Visualizer

    class VizCall(FakeAudioCall):
        def __init__(self):
            super().__init__()
            self.started = []

        async def start_visualizer(self, width, height, preset, screen):
            self.started.append((width, height, preset, screen))
            return preset or "Neon Bloom"

        def visualizer_preset(self, preset, step):
            return preset or ("Purple Haze" if step == "next" else "Sunrise")

        def stop_visualizer(self):
            self.started.append("stopped")

    async def run():
        call = VizCall()
        vc = VoiceClient.__new__(VoiceClient)
        vc._call, vc._player, vc._paused, vc.source, vc.visualizer = call, None, asyncio.Event(), None, None
        vc._paused.set()
        vc.is_connected = lambda: True
        done = asyncio.Event()
        vc.play(PCMAudio(bytes(STEREO_FRAME_BYTES * 5), stereo=True), after=lambda e: done.set(), visualizer={"preset": "Vortex"})
        await asyncio.wait_for(done.wait(), 5)
        assert call.started == [(640, 360, "Vortex", False)]
        assert isinstance(vc.visualizer, Visualizer) and vc.visualizer.preset == "Vortex"
        assert vc.visualizer.next_preset() == "Purple Haze"
        assert vc.visualizer.set_preset(7) == "7"
        vc.visualizer.stop()
        assert call.started[-1] == "stopped" and vc.visualizer is None

    asyncio.run(run())
