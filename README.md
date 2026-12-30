# So What (搜啥呢) v1.0

一个平平无奇、甚至有点嚣张的本地文件搜索工具，使用 Rust + 纯原生 Win32 GDI / `SysListView32` 编写，零 GPU / OpenGL / DirectX 依赖。

## 特性

- **极速索引**：默认请求管理员权限（`requireAdministrator`），优先走 Windows NTFS `FSCTL_ENUM_USN_DATA`（1 MB 缓冲、`FxHasher`、仅目录入哈希表）秒级枚举；非 NTFS 或无权限时自动回退多线程 `FindFirstFileExW` 并行遍历。
- **二进制缓存**：索引持久化到 `%APPDATA%\ShanDian\finder.db`，二次启动秒开。
- **搜索与筛选**：
  - 多关键词空格分词（AND）
  - 通配符 `*` / `?`
  - 中文拼音全拼与首字母惰性匹配
  - 7 大分类筛选（所有 / 图片 / 文档 / 视频 / 音频 / 手机应用 / 目录）
  - 默认排除系统目录（`%WINDIR%`，可在设置中移除）
  - 默认按文件名升序排列，支持点击表头切换排序
- **系统原生体验**：
  - 按扩展名缓存 Windows 原生 16×16 文件与文件夹图标
  - 按需懒加载文件大小与修改时间
  - 右侧图片缩略图 / 文本片段预览与 8 色文件标记
  - 右键打开、打开文件路径（`/select,"..."`）、拷贝信息、搜索/排除当前目录、批量移入回收站与极速彻底删除
- **快捷键**：
  - `Alt + Space`：全局显示 / 隐藏主窗口
  - `Shift + K`：清除当前搜索目录
  - `F5`：重建索引
  - 双击结果：打开文件或目录

## 下载

前往 [Releases](https://github.com/aland685/so-what/releases) 下载最新单文件绿色版 `SoWhat.exe`（Windows x64，双击会自动请求管理员权限以启用 NTFS 秒扫）。

## 从源码编译（WSL / Linux 交叉编译）

需要 `x86_64-pc-windows-gnu` Rust target 以及 `mingw-w64`（含 `windres`）：

```bash
./build.sh
```

输出位于 `target/x86_64-pc-windows-gnu/release/SoWhat.exe`。
