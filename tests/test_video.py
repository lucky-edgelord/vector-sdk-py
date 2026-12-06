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
