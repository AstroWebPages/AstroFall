import asyncio
import json

from freefall.mcp.companion_status import CompanionStatusServer


async def request(port, body):
    reader, writer = await asyncio.open_connection("127.0.0.1", port)
    writer.write(json.dumps(body).encode() + b"\n")
    await writer.drain()
    response = json.loads(await reader.readline())
    writer.close()
    await writer.wait_closed()
    return response


def test_companion_status_endpoint_authenticates_and_reports_only_connection(tmp_path):
    async def run():
        status = await CompanionStatusServer(tmp_path).start()
        endpoint = json.loads(status.path.read_text(encoding="utf-8"))
        try:
            denied = await request(endpoint["port"], {"op": "status", "token": "wrong"})
            assert denied == {"error": "unauthorized"}

            connected = await request(
                endpoint["port"],
                {"op": "status", "token": endpoint["token"]},
            )
            assert connected == {"value": {"connected": True}}

            unsupported = await request(
                endpoint["port"],
                {"op": "tasks", "token": endpoint["token"]},
            )
            assert unsupported == {"error": "unsupported operation"}
        finally:
            path = status.path
            await status.close()
        assert not path.exists()

    asyncio.run(run())
