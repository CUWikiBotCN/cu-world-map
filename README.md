# CU 地层地图

> 非官方工具，与《Casualties Unknown》的开发者无关。

实验性的网页地图查看器：打开 [CuWorldExport](https://github.com/Werewolf-Wu/cu-world-export) 导出的 `.cuwe.zip`，在浏览器里查看《Casualties Unknown》的整层地图。

## 现在能做什么

- 在本地读取 `.cuwe.zip` 或导出目录，显示层号、地图尺寸、区块、物块、液体、对象、精灵、渲染参数等元数据。
- 用 WebGPU 画出整层地图：背景、物块及其朝向、精灵图、其他 Tilemap、液体粒子；`LineRenderer` 画成逐段四边形（生物腿、抓取草触手、绳索），带贴图的线暂用纯色并给出警告。
- 液体在 CPU 上按游戏 `FluidManager.SimulationStep` 沉降，再用导出的 7 种材质纹理和近似 Shader Graph 公式着色。
- Light2D 光照：全局光、点光/聚光、sRGB 衰减表和线性空间混合。体积光在其最高目标排序层结束后叠加。导出器 0.2.0 及以后带 `render` 段的导出可以切换“光照/无光照”；旧导出保持无光照。
- 墙洞天空：按 `WallHole` 材质的颜色、值噪声、地平线和月亮绘制，不再显示白色遮罩。
- 群系调色：按导出时的 URP LDR 参数生成 32³ LUT，在最终画面里三线性查表。
- 泛光：按导出的阈值和软膝提取亮部，在最多四个尺度上模糊并按散射系数合成，再应用导出的强度和颜色。
- 屏幕色阶化：按导出时 `_PosterizeSteps` 和 `_Brightness` 对线性颜色做最终量化，暗部呈现游戏里的色阶。
- 第 9 层跟随光：读取 `WWMRLight` 的精灵光 Cookie，按导出相机位置乘 0.74 固定在光照图上，用镜像采样铺满整层。
- 拖动平移，滚轮或双击缩放；可以一键回到导出时的相机位置或适应整层。
- 在「显示」中按类型显示名、原始名称、名称键、类型 ID 或组名搜索，地图会标出可见的匹配对象。勾选「悬停显示物体信息」后，指针停留 120 毫秒即可查看名称、分组和原名；首次打开时默认关闭。
- CuWorldExport 0.3.3 包优先显示导出时的游戏文字。检查器可查看导出语言和名称键；物品自定义标签只用于对应实例。同名商人按当前类型 ID 分开筛选。旧包和缺译项继续使用查看器说明名，可在 `public/config/type-labels.json` 中编辑。
- 客户端导出可在「检查 → 联机与模组」勾选「显示同步可信区域」，查看各格的核对时间、来源和当前检查范围。
- 开始界面和地图界面都能接收拖放；地图打开后把新的 `.cuwe.zip` 拖进窗口即可直接替换。
- 图层开关直接对应导出分类：背景（ChunkBack）、液体（Fluid）、世界（world）、玩家（player）、场景（scene），可以分别隐藏。
- 对象分组规则在 `public/config/object-groups.json`，按组件类型和 `base_name` 匹配；修改后刷新页面生效，不需要重新编译 wasm。编辑器校验用 `config/object-groups.schema.json`。
- 观察者（Observer）默认隐藏，和私有渲染器的 `auto` 行为一致；只有 `immortalsnail` 跑局才显示。
- 墙洞天空按每个连通孔洞分别取景，不再把一个 64×64 墙洞贴图里的所有孔洞当成同一个中心。
- “提亮”对应游戏控制台的 `fullbright`：环境光增加 0.7，点光仍然保留；不是屏幕色阶化后的游戏“亮度”设置，也不模拟角色类型 1 的夜视（0.2）和 800 级色阶；游戏“亮度”目前直接使用导出值。
- 点击「保存图片…」可按画布的 1×、2×、4× 导出当前视野，也可按每格 8 像素导出整层 PNG。整层导出沿用当前泛光设置，分块时渲染相邻区域并裁去重叠边缘。对话框列出图片尺寸、内存估算和设备限制。
- 按视野分块绘制；生产构建下打开 10.6 MB 的导出，本机实测约 1.5 秒看到首屏。
- 校验导出包的基本结构；导出器警告和缺失文件会列在界面上。

雾、雨、蓝心脉冲和屏幕折射等全屏效果对象会被跳过。液体着色器是近似实现：屏幕空间噪声、水面场景折射和岩浆自发光叠加没有逐项复刻。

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

不传 `--width` / `--height` 时按整层 8 像素每格输出。默认按导出包里的光照、泛光、调色和色阶化渲染；`--fullbright` 给环境光加 0.7，`--no-lighting` 关闭光照，`--no-post` 关闭泛光、调色和色阶化。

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

渲染器用线性色彩空间混合，输出到 sRGB。和 `preview.py` 对照时，液体形状和颜色、房间背景 Tilemap 会有差别：预览器把液体画成一层再混合，忽略其他 Tilemap，并按 sRGB 混合。早期版本和私有渲染器对照第 0 层出生点附近 128×128 格：`--no-post`（仅光照）平均绝对差 1.62/255；光照、泛光、调色和色阶化全开时 3.19/255，中位亮度比 1.00。第 9 层同一区域（含真实 `WWMRLight`）：`--no-post` 平均绝对差 1.99/255，差值 >10 的像素 2.45%；关闭跟随光后为 0.16/255。差异主要来自液体着色近似、墙洞天空、泛光的形状和体积光的绘制位置。

参考用的私有渲染器、真实导出包和截图只在本地 `_ref/`，已被 git 忽略，不进入仓库。

## 本机测量

2026-12-01，Windows 本机 Edge 158（Playwright 无头，WebGPU），1280×800。用生产构建分别打开 round19 客户端 L0（11.02 MB）和 20261129T142437Z 的 L9（11.90 MB）。每包测两次，每次使用新的浏览器上下文，共用浏览器进程。

| 测量                                      | L0                 | L9                 |
| ----------------------------------------- | ------------------ | ------------------ |
| 读文件到首帧提交呈现                      | 1.768 / 1.393 s    | 1.330 / 1.318 s    |
| worker 解包解析 / 建场景                  | 90–97 / 418–465 ms | 83–90 / 398–429 ms |
| GPU 场景创建、上传及校验                  | 586–882 ms         | 508 ms             |
| wasm 线性内存（查看器 / worker）          | 84.7 / 110.6 MiB   | 86.9 / 127.0 MiB   |
| GPU 缓冲区分配（不含纹理）                | 24.1 MiB           | 41.1 MiB           |
| 切换物体分组到下一帧提交（各 20 次）      | 2.4–18.8 ms        | 3.1–13.6 ms        |
| 1 秒内滚轮缩放 20 次，浏览器 rAF 回调频率 | 164–165 Hz         | 165 Hz             |

wasm 为 2.25 MB，gzip 659 kB。L0 两次首帧的差异主要出现在上传阶段；四次加载中有一次超过设计目标 1.5 s，40 次筛选中有一次超过 16 ms。交互频率按浏览器 rAF 回调计数。GPU 行记录已知缓冲区字节，不包含图集、渲染目标和驱动开销。

浏览器实测还覆盖换包失败和重试、重叠对象的贴图预览，以及跳帧后无需新输入即可补画。触屏快速甩开抽屉后的首次轻点仍待实体设备复验。

## 部署

[在线查看器](https://map.hao-ming.top/) 由 GitHub Pages 托管。提交到 main 后，GitHub Actions 并行检查原生 Rust 和网页；网页检查与发布共用同一次 release wasm 编译。通过检查后自动部署。

## 许可

AGPL-3.0-or-later，见 [LICENSE](LICENSE)。网页页脚链接到源码仓库。
