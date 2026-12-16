---
name: spine-export
description: Export this chat to a text file, to hand to another AI or a person for review. Use when the user asks to export, save or share the chat or conversation, with or without the files it touched.
---

<!-- Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved. Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE. -->

# Export this chat

Run this, adding only the flags the user asked for:

```powershell
python "$env:LOCALAPPDATA\Programs\Spine\export_chat.py"
```

- no flags: the conversation as text only (what was said, plus one line per tool used);
- `--files`: also a separate zip of the files the chat attached, read or edited;
- `--redact`: hide paths, names, tokens and e-mail addresses (suggest it when the reader is an outside service);
- `--out <folder>`: where to save (default: the Spine folder in Documents).

Tell the user the file paths it prints, and what it left out. It only writes local files. Never upload or send them
yourself: that is the user's choice.
