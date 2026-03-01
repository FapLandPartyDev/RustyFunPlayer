import { appendFileSync } from "node:fs";
import { setTimeout as delay } from "node:timers/promises";
const [port, receipt] = process.argv.slice(2);
for (let attempt = 0; ; attempt++) {
  try {
    const socket = new WebSocket("ws://127.0.0.1:" + port);
    socket.binaryType = "arraybuffer";
    await new Promise((resolve, reject) => {
      socket.addEventListener("error", reject, { once: true });
      socket.addEventListener("open", resolve, { once: true });
    });
    const finished = new Promise(resolve => socket.addEventListener("close", resolve, { once: true }));
    socket.addEventListener("message", event => {
      const wire = typeof event.data === "string" ? event.data : new TextDecoder().decode(event.data);
      appendFileSync(receipt, JSON.stringify({ time: Number(process.hrtime.bigint()) / 1e9, wire, hex: Buffer.from(event.data).toString("hex") }) + "\n");
    });
    socket.send(JSON.stringify({ identifier: "MFP-Rotation-Fixture", address: "fixture-01", version: 0 }));
    console.log("Device connected");
    await finished;
    break;
  } catch (error) {
    if (attempt >= 100) throw error;
    await delay(100);
  }
}
