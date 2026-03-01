# Native Handy firmware-v4 protocol workflows

The same Linux GPUI executable ran real mpv against an isolated HTTPS peer implementing the Handy REST v3 and Hosting v2 contracts. The fixture required its own CA, checked the API headers and request deadlines, and kept the file-hosting requests free of device credentials. Each desktop run connected, saved masked credentials through the OS vault, reopened, and returned the peer to Idle. [Handy REST v3](https://www.handyfeeling.com/api/handy-rest/v3/docs/) · [Hosting v2](https://www.handyfeeling.com/api/hosting/v2/docs/)

- **HDSP** issued exact range-mapped targets near 0.32 and 0.68 with the expected 10,000 ms and 15,000 ms durations. [Wire](hdsp/wire.jsonl)
- **HSP** streamed increasing point timestamps and validated acknowledged buffers. The separate capped run started at the reported slider position of 50 with an atomic Play and Add at time zero. The independent reviewer checked 55 points and a peak commanded speed of 0.238095 against a range-scaled cap of 0.24. [Uncapped wire](hsp/wire.jsonl) · [Capped wire](hsp-capped/wire.jsonl)
- **HSSP** uploaded the selected range-mapped script through the hosting endpoint, followed real mpv position and pause, and stopped on close. The app labels that upload in the HSSP mode. It rejects offload while the axis has an active speed or smart limit. [Wire](hssp/wire.jsonl)

Physical firmware, installed NixOS, close visual review, delayed refill and starvation recovery remain open. HSP asks the firmware to pause on starvation and checks the last acknowledged delivery horizon. Continuous threshold and starvation events still need integration. Four concurrent X11 fixture runs timed out during window startup. The solo runs recorded here completed against the same frozen build.
