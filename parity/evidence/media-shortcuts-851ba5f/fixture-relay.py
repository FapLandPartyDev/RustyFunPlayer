#!/usr/bin/env python3
"""Private Secret Service relay with an explicit OpenSession gate."""
import argparse
import asyncio
import json
import time
from pathlib import Path

from jeepney import DBusAddress, HeaderFields, MessageType, new_error, new_method_call, new_method_return
from jeepney.bus_messages import message_bus
from jeepney.io.asyncio import DBusRouter, open_dbus_connection

NAME = "org.freedesktop.secrets"


async def serve(args):
    async with await open_dbus_connection(args.front) as front, await open_dbus_connection(args.back) as back:
        async with DBusRouter(front) as front_router, DBusRouter(back) as back_router:
            reply = await front_router.send_and_get_reply(message_bus.RequestName(NAME))
            assert reply.body == (1,)
        async with DBusRouter(back) as back_router:
            args.started.touch()

            async def forward(message):
                fields = message.header.fields
                name = fields[HeaderFields.member]
                def record(event):
                    print(json.dumps({"event":event,"name":name,"time":time.monotonic()}), flush=True)
                if name in ("OpenSession", "SearchItems", "GetSecret", "GetSecrets"):
                    record("held")
                    while not args.release.is_file():
                        await asyncio.sleep(0.02)
                record("forward")
                call = new_method_call(
                    DBusAddress(fields[HeaderFields.path], NAME, fields.get(HeaderFields.interface)),
                    name, fields.get(HeaderFields.signature), message.body,
                )
                reply = await back_router.send_and_get_reply(call)
                signature = reply.header.fields.get(HeaderFields.signature)
                if reply.header.message_type == MessageType.error:
                    outbound = new_error(
                        message, reply.header.fields[HeaderFields.error_name], signature, reply.body,
                    )
                else:
                    outbound = new_method_return(message, signature, reply.body)
                await front.send(outbound)
                record("returned")

            async with asyncio.TaskGroup() as payload:
                while True:
                    incoming = await front.receive()
                    if incoming.header.message_type == MessageType.method_call:
                        payload.create_task(forward(incoming))


parser = argparse.ArgumentParser()
parser.add_argument("--front", required=True)
parser.add_argument("--back", required=True)
parser.add_argument("--release", type=Path, required=True)
parser.add_argument("--started", type=Path, required=True)
asyncio.run(serve(parser.parse_args()))
