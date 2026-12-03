# The human voice of Gloss

These files are the Phonon 31m English speech model by Gradium, from
https://huggingface.co/gradium/phonon-31m-en at commit 92741c5b07d085ff840e26fea8ce43110b87852f.
The weights, the tokenizer and the voice are under the Apache License 2.0 (LICENSE-APACHE.txt). Nothing in them was changed.
The speech is made on this computer; no text leaves it. The voice is synthetic: it is the teacher's voice of this program, not a person.

`model.q8.gguf` (64.5 MB) is not kept in git. `tools/get-voice.ps1` fetches it and checks every file against SHA256SUMS.
`tools/install.ps1` copies this folder to the install folder as `voice`. Without it Gloss speaks in the Windows voice.
