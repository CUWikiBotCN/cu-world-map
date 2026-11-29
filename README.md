# CU 地层地图

> 非官方工具，与《Casualties Unknown》的开发者无关。

实验性的网页地图查看器：打开 [CuWorldExport](https://github.com/Werewolf-Wu/cu-world-export) 导出的 `.cuwe.zip`，在浏览器里查看《Casualties Unknown》的整层地图。

## 现在能做什么

- 在本地读取 `.cuwe.zip` 或导出目录，显示层号、地图尺寸、区块、物块、液体、对象、精灵、渲染参数等元数据。
- 用 WebGPU 画出全亮整层地图：背景、物块及其朝向、精灵图、其他 Tilemap、液体纯色粒子。
- 拖动平移，滚轮或双击缩放；可以一键回到导出时的相机位置或适应整层。
- 按视野分块绘制；生产构建下打开 10.6 MB 的导出，本机实测约 0.4 秒看到首屏。
- 校验导出包的基本结构；导出器警告和缺失文件会列在界面上。

光照、液体着色器和后期效果还没接入。当前图是全亮图，不计算 Light2D 光照。

网站不托管地图、导出包或游戏素材。导出包只在浏览器里用 wasm 读取，不上传到任何服务器。

## 开发

需要 Node 24+、pnpm 12、Rust 1.100（`rust-toolchain.toml` 已固定）和 `wasm32-unknown-unknown` 目标。

```sh
pnpm install
pnpm dev
```

`pnpm dev` 会先编译 wasm。Windows 上脚本使用 `tools/wasm-bindgen-0.2.130-x86_64-pc-windows-msvc/wasm-bindgen.exe`；其他平台把 wasm-bindgen 0.2.130 放到 `PATH`，或用 `WASM_BINDGEN` 指定路径。

常用命令：

| 命令                                                                        | 内容                                  |
| --------------------------------------------------------------------------- | ------------------------------------- |
| `pnpm build`                                                                | 构建发布版 wasm 和静态网站到 `dist/`  |
| `pnpm test`                                                                 | Rust wasm 绑定 + Vitest，读取合成导出 |
| `pnpm check`                                                                | Svelte 与 TypeScript 类型检查         |
| `pnpm lint`                                                                 | Biome 检查                            |
| `cargo test`                                                                | Rust 读取器测试                       |
| `cargo clippy --workspace --all-targets`                                    | Rust lint                             |
| `cargo build --release -p cu-world-map-web --target wasm32-unknown-unknown` | 单独构建 wasm                         |

本机无窗口渲染（用于和参考图对照）：

```sh
cargo run --release -p cu-world-map-render --example headless -- \
  export.cuwe.zip out.png --width 1024 --height 1024 --center 0 448 --ppu 8
```

不传 `--width` / `--height` 时按整层 8 像素每格输出。

## 目录

```
crates/core/   读取和校验导出包，整理元数据，后续整理场景数据
crates/render/ wgpu 管线、WGSL 和视图变换
crates/web/    wasm-bindgen 接口
src/           Svelte 5 界面
scripts/       wasm 构建脚本
fixtures/      合成导出和参考预览图
public/        CNAME 等静态文件
```

## 测试数据

`fixtures/synthetic.cuwe.zip` 由插件仓库的 `examples/minimal/make_synthetic.py` 生成，是确定性的合成数据：物块和精灵都由程序画出，不含游戏素材。`fixtures/synthetic-preview.png` 是同一份数据的参考预览。测试不依赖游戏文件。

渲染器用线性色彩空间混合，输出到 sRGB。和 `preview.py` 对照时，液体形状和颜色、房间背景 Tilemap 会有差别：预览器把液体画成一层再混合，忽略其他 Tilemap，并按 sRGB 混合。和私有渲染器的全亮图对照时，背景、物块和精灵的中位亮度比为 1.00。

参考用的私有渲染器、真实导出包和截图只在本地 `_ref/`，已被 git 忽略，不进入仓库。

## 部署

`public/CNAME` 指向 `map.hao-ming.top`，Pages 工作流在 `.github/workflows/pages.yml`。仓库和 Pages 尚未创建或开启；首次对外操作前会先征求确认。

## 许可

AGPL-3.0-or-later，见 [LICENSE](LICENSE)。网页页脚链接到源码仓库。
