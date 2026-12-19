"""Authenticated, read-only status endpoint for the Windows companion UI."""

import asyncio
import hmac
import json
import os
import secrets
import tempfile
from contextlib import suppress
from pathlib import Path


class CompanionStatusServer:
    def __init__(self, directory: Path | None = None):
        self.directory = directory or (Path.home() / ".freefall")
        self.token = secrets.token_hex(32)
        self.server = None
        self.path = None

    async def start(self):
        self.directory.mkdir(mode=0o700, parents=True, exist_ok=True)
        self.server = await asyncio.start_server(self._handle, "127.0.0.1", 0, limit=4096)
        port = self.server.sockets[0].getsockname()[1]
        self.path = self.directory / f"companion-{os.getpid()}-{secrets.token_hex(4)}.json"
        temporary = None
        try:
            fd, name = tempfile.mkstemp(dir=self.directory, prefix=self.path.name + ".", suffix=".tmp")
            temporary = Path(name)
            with os.fdopen(fd, "w", encoding="utf-8") as endpoint:
                json.dump({"port": port, "token": self.token}, endpoint)
            os.replace(temporary, self.path)
        except BaseException:
            if temporary is not None:
                temporary.unlink(missing_ok=True)
            self.server.close()
            await self.server.wait_closed()
            self.server = None
            raise
        return self

    async def close(self):
        try:
            if self.path is not None:
                self.path.unlink(missing_ok=True)
                self.path = None
        finally:
            if self.server is not None:
                self.server.close()
                await self.server.wait_closed()
                self.server = None

    async def _handle(self, reader, writer):
        try:
            try:
                line = await asyncio.wait_for(reader.readline(), timeout=2)
                request = json.loads(line)
            except (asyncio.TimeoutError, ValueError):
                request = None

            if not isinstance(request, dict):
                response = {"error": "invalid request"}
            elif not isinstance(request.get("token"), str) or not hmac.compare_digest(
                request["token"], self.token
            ):
                response = {"error": "unauthorized"}
            elif request.get("op") != "status":
                response = {"error": "unsupported operation"}
            else:
                response = {"value": {"connected": True}}

            writer.write(json.dumps(response, separators=(",", ":")).encode() + b"\n")
            await asyncio.wait_for(writer.drain(), timeout=2)
        except (ConnectionError, asyncio.TimeoutError):
            pass
        finally:
            writer.close()
            with suppress(ConnectionError):
                await writer.wait_closed()
