import pytest

import vector
from conftest import FakeNative


@pytest.mark.asyncio
async def test_choose_blossom_servers(harness_factory):
    h = await harness_factory(vector.Client())
    c = h.client
    assert c.set_blossom_servers(["https://files.example"]) == ["https://files.example"]
    assert h.native.calls[-1] == ("set_blossom_servers", ["https://files.example"], False)
    c.add_blossom_server("https://more.example")
    assert c.enabled_blossom_servers() == ["https://more.example", "https://files.example"]
    assert c.remove_blossom_server("https://more.example") is True
    assert c.reset_blossom_servers() == ["https://magnitude.vectorapp.io"]


@pytest.mark.asyncio
async def test_blossom_servers_given_at_start_apply_on_login(monkeypatch):
    fake = FakeNative()

    class Mod:
        class VectorException(Exception):
            pass

        class NativeBot:
            @staticmethod
            async def build(**kw):
                return fake

    monkeypatch.setattr(vector.client, "_native_module", lambda: Mod)
    c = vector.Client(blossom_servers=["https://files.example"])
    try:
        await c.login("nsec1x")
    except Exception:
        pass  # what happens after the native build isn't under test here
    assert ("set_blossom_servers", ["https://files.example"], False) in fake.calls
    vector.client._ACTIVE_CLIENT = None
