#!/bin/sh
export PATH="$HOME/.cargo/bin:$HOME/mingw-root/usr/bin:$PATH"
export LD_LIBRARY_PATH="$HOME/mingw-root/usr/lib/x86_64-linux-gnu:$HOME/mingw-root/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export CC_x86_64_pc_windows_gnu="$HOME/mingw-root/x86_64-w64-mingw32-gcc-wrap"
export AR_x86_64_pc_windows_gnu="$HOME/mingw-root/usr/bin/x86_64-w64-mingw32-ar"
cd "$HOME/shandian-rs" || exit 1
exec cargo build --release --target x86_64-pc-windows-gnu
