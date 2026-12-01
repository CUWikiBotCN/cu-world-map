# 查看器改版设计稿（阶段 0）

创建日期：2026-11-30。状态：阶段 0 已确认（2026-11-30）；阶段 2 已实现，阶段 3 待开始。本文只写设计，不改代码。

本文记录查看器的界面与交互设计。许可证和构建说明见仓库根目录。

## 0. 结论

- 地图画布铺满窗口。顶栏、显示面板、检查器、状态条和缩放控件都是悬浮在地图上的半透明面板。
- 左下显示面板按“玩家能理解的类别”分组，分组规则集中在一张表里；每个分组和每个具体类型都能单独开关，并显示数量。
- 所有显示参数收进一份 `ViewSettings`。界面持有唯一状态，改动一次调用一次 `viewer.apply(settings)`；不再有逐个开关的 wasm 方法。
- 渲染器改成有序图层列表。第一个实际叠加层是联机客户端导出里的“同步可信区域”，用它验证“只新增一个图层和一个设置字段”的扩展方式。
- 阶段 0 只交付本文和本地统计。界面截图、性能数字在阶段 2、3 的实现回报里补。

## 1. 目标与非目标

### 1.1 目标

1. 地图全屏，信息进悬浮面板；面板可收起，`H` 全部隐藏。
2. 重做控件文字和布局；去掉 Unity 分类、状态翻转按钮和无效的“提亮”。
3. 每个显示参数都能单独调；提供几套预设，改过参数后显示“自定义（基于 X）”。
4. 渲染器有图层抽象；以后加“高亮某种方块”只需新增图层和设置字段。
5. 原来地图下方的数据、警告、联机/模组信息都有去处：右侧检查器。
6. 参考成熟地图工具的交互，但不复制素材或代码。

### 1.2 非目标

- 本次不实现“高亮某种方块”。只保证架构能干净地加进去，并用同步可信区域叠加层验证。
- 不要求导出格式迁就查看器。缺少的数据写成导出器需求，不靠猜。
- 不在公开仓库放游戏素材、真实导出包、私有渲染器的 `assets/` 或参考图。
- 阶段 0 不改代码，不发布网站。

## 2. 布局

### 2.1 桌面（宽度 ≥ 960 px）

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ [第 9 层 · 必须抵达之地 ▾] [⚠ 2]                    [打开文件] [保存图片…] [⋯] │
│                                                                              │
│ ┌─────────────────┐                                       ┌────────────────┐ │
│ │ 显示            │                                       │ 检查器          │ │
│ │ 预设 [游戏画面▾]│                                       │ 本层 选中 数据   │ │
│ │ 光照 [游戏|全亮]│                                       │ 联机与模组      │ │
│ │ 暗部提亮 ─●──── │          地图画布（铺满窗口）             │ ────────────── │ │
│ │ 后处理 ☑        │                                       │ 第 9 层         │ │
│ │                 │                                       │ 必须抵达之地     │ │
│ │ 分组      搜索… │                                       │ 跑局 / 环境 / … │ │
│ │ ☑ 地形          │                                       │                │ │
│ │ ☑ 背景墙   256  │                                       │                │ │
│ │ ☑ 液体          │                                       │                │ │
│ │ ☑ 光源          │                                       │                │ │
│ │ ☑ 玩家      1 ▸ │                                       │                │ │
│ │ ☑ 生物     79 ▸ │                                       │                │ │
│ │ ☑ 物品    250 ▸ │                                       │                │ │
│ │ …               │                                       │                │ │
│ │ 高级 ▸          │                                       │                │ │
│ └─────────────────┘                                       └────────────────┘ │
│ 格 512, 803 · 石块 · 水 · 4.0 px/格 · 悬停：晶簇              [+] [−] [⤢] [◎] │
└──────────────────────────────────────────────────────────────────────────────┘
```

- 画布：`position: fixed; inset: 0`，`width: 100vw; height: 100vh`；`touch-action: none`。面板不占布局，只覆盖在画布上。
- 顶栏：高 48 px，左右各留 12 px；左端是层按钮和警告徽标，右端是文件、保存和菜单。没有品牌栏和副标题。
- 显示面板：默认展开，宽 300 px，左边 12 px，顶部 60 px，最大高度 `calc(100vh - 140px)`，内部滚动。
- 检查器：默认收起，宽 340 px，右边 12 px，顶部 60 px，最大高度同显示面板。层按钮、警告徽标、选中对象都会打开它。
- 状态条：高 32 px，贴底；左侧只读文字，右侧小号“源码”链接。缩放控件在状态条上方、右下角，纵向排列 `+`、`−`、`⤢`、`◎`。
- 面板样式：半透明表面色 + 背景模糊 + 1 px 边框 + 10 px 圆角 + 轻阴影；不遮挡地图的空白区域不接收指针事件。
- 面板标题栏可点击收起；收起后保留一个窄条/图标，再点展开。面板宽度和收起状态存入 `localStorage`。

### 2.2 窄屏（宽度 < 960 px）

```
┌──────────────────────────────┐
│ [第 9 层 ▾] [⚠ 2]      [打开] [⋯] │
│                              │
│         地图（全屏）           │
│                              │
│  [显示] [检查器]  ← 底部抽屉标签 │
│ ┌──────────────────────────┐ │
│ │ 抽屉内容（可上拉/下拉）      │ │
│ └──────────────────────────┘ │
│ 格 512, 803 · 4 px/格  [+] [−] │
└──────────────────────────────┘
```

- 显示面板和检查器改成底部抽屉，共用一组标签 `显示` / `检查器`；默认收起，只露出标签条。
- 抽屉最大高度 60vh，向上拖动展开，向下拖动收起；内容区域独立滚动。
- 顶栏只保留层按钮、警告、`打开文件` 图标和 `⋯`；`保存图片…` 移到 `⋯` 菜单，或保留图标（空间允许时）。
- 触控目标至少 44×44 px；状态条只显示坐标、方块/液体和缩放；悬停提示改为点选后显示。
- 横屏窄高时抽屉改为右侧窄面板，避免遮住地图中心。

### 2.3 空白、加载、错误

- 没有打开文件：整个窗口是拖放区，中央一张说明卡片：
  - 标题 `打开 CuWorldExport 导出包`
  - 说明 `把 .cuwe.zip 拖进窗口，或选择文件。文件只在本地读取，不会上传。`
  - 按钮 `选择文件…`
  - 次要文字 `非官方工具，与游戏开发者无关。`
  - WebGPU 不可用时，卡片上直接显示原因和浏览器要求，不进入地图。
- 加载中：画布清为背景色，中央进度卡片；步骤 `读取文件 → 解压 → 解析地图 → 准备贴图 → 上传 GPU`，当前步骤高亮；能取消时提供 `取消`。
- 打开失败：卡片显示错误摘要和 `重试`、`选择其他文件`；详细错误进检查器“数据 → 错误”。
- 拖入新文件：地图保留到新文件解析成功，再原子替换；解析失败保留旧地图并提示。避免先清空再失败。

### 2.4 隐藏全部面板

- `H` 隐藏顶栏、显示面板、检查器、状态条和缩放控件，只留地图；再按 `H` 恢复。
- 隐藏时在右下角显示 2 秒提示 `按 H 显示面板`，不拦截指针。
- 隐藏状态不写入 `localStorage`，刷新后恢复显示。

## 3. 控件与文字

### 3.1 顶栏

| 位置 | 文字 | 类型 | 行为 | 说明 |
|---|---|---|---|---|
| 左 | `第 N 层 · 标题 ▾` | 按钮 | 打开检查器“本层” | 标题过长省略，悬停显示完整标题 |
| 左 | `⚠ N` | 徽标按钮 | 打开检查器“数据 → 警告” | `N` 为导出器警告 + 查看器警告（缺贴图、未知模式、图集满等）的总数；只有总数 > 0 时显示 |
| 右 | `打开文件` | 按钮 | 打开文件选择器 | `Ctrl+O`；也接受拖放 |
| 右 | `保存图片…` | 按钮 | 打开保存图片对话框 | 只导出画布，不包含面板 |
| 右 | `⋯` | 菜单按钮 | 打开菜单 | 见 3.4 |

顶栏不显示“换文件”“回到相机”“整层”“提亮”等旧按钮；这些动作分别进 `打开文件`、缩放控件和显示面板。

### 3.2 显示面板

| 区域 | 文字 | 类型 | 行为 | 说明 |
|---|---|---|---|---|
| 标题 | `显示` | 标题 | 点击收起/展开 | 右侧有收起箭头 |
| 预设 | `预设` + 下拉 | 下拉 | 选择预设 | 选项见第 6 节；改过参数后显示 `自定义（基于 X）` |
| 光照 | `光照` + `游戏光照` / `全亮` | 分段控件 | 切换 `lighting` | 当前状态由选中项表示，不用“点击后状态”文字 |
| 暗部提亮 | `暗部提亮` + 滑块 0–100% | 滑块 | 调 `ambient_boost` | 刻度上标 `游戏 fullbright`（70%）；全亮模式下禁用并显示原因 |
| 后处理 | `后处理` | 勾选框 | 开关 `post.enabled` | 调色、泛光、色阶的总开关；细项在“高级” |
| 分组 | `分组` + 搜索框 + `全部显示` / `全部隐藏` | 列表工具条 | 搜索类型、批量开关 | 见第 4 节 |
| 地形 | `地形` | 勾选框 | 开关物块层 | 单独一行，不在分组列表内 |
| 背景墙 | `背景墙` + 数量 | 勾选框 | 开关 ChunkBack / 背景 | 属于分组列表，但排在分组最前 |
| 液体 | `液体` + 数量 | 勾选框 | 开关液体 | 沉降和着色方式在“高级” |
| 光源 | `光源` + 数量 | 勾选框 | 总开关所有 `Light2D` | 不单独计数对象；关闭后只剩环境光 |
| 分组行 | 名称 + 数量 + `▸` | 勾选框 + 展开按钮 | 开关整组；展开显示类型 | 半选状态表示部分类型关闭 |
| 类型行 | 中文名 + 数量 | 勾选框 | 开关单个类型 | 悬停显示原始 `base_name`；`Alt+点击` 只看这个 |
| 高级 | `高级 ▸` | 折叠区 | 展开细项 | 见 3.3 |

分组列表顺序（从上到下）：地形、背景墙、液体、光源、玩家、生物、物品、箱子与容器、设施、陷阱与危险、植物、晶体与矿物、尸体、商人、笔记与文字、场景装饰、其他。

### 3.3 高级

| 文字 | 类型 | 字段 | 说明 |
|---|---|---|---|
| `光源总强度` | 滑块 0–200% | `light_intensity` | 乘到所有点光和体积光 |
| `调色` | 勾选框 | `post.color_grading` | 群系 LUT |
| `泛光` | 勾选框 + 强度滑块 0–200% | `post.bloom` / `post.bloom_intensity` | 泛光强度是导出值的倍率 |
| `色阶` | 勾选框 + 级数输入 2–1024 | `post.posterize` / `post.posterize_steps` | 默认取导出 `_PosterizeSteps`，通常是 124 |
| `亮度` | 滑块 0–100% | `post.brightness` | 对应游戏 `brightness`，色阶后的平方根提亮 |
| `液体沉降` | 勾选框 | `liquids.settle` | 关闭后按导出原样画 |
| `液体着色` | 分段：`游戏着色器` / `纯色` | `liquids.shading` | 纯色用于对比和低端设备 |
| `墙洞天空` | 下拉：`视口取样` / `整层取样` / `纯色` | `wallhole` | 默认视口取样，和当前实现一致 |
| `第 9 层跟随光` | 下拉：`导出相机位置` / `逐点` / `关闭` | `wwmr` | 默认导出相机位置 |
| `被 mod 关掉的对象` | 下拉：`按游戏状态` / `按导出原样` | `inactive_objects` | 默认按游戏状态，即把 `inactive_by` 对象视为活动 |
| `其他玩家` | 勾选框 | `other_players` | 只在联机导出显示；默认显示 |
| `物体来源` | 分段：`全部` / `本地生成` / `主机同步` | `object_source` | 只在 `multiplayer.role` 为 `client` 时显示；默认“全部”，按客户端看到的样子显示 |
| `标出主机同步的物体` | 勾选框 | `host_synced_overlay` | 只在客户端导出显示；用叠加层标出 `net_synced` 物体 |
| `观察者` | 下拉：`自动` / `显示` / `隐藏` | `observer` | 自动 = 只有 `immortalsnail` 跑局显示 |
| `背景色` | 勾选框 `跟随导出` + 颜色选择 | `background` | 关闭跟随后使用自定义颜色 |
| `缩小时` | 分段：`平滑` / `像素` | `minification` | 平滑使用 mipmap + 线性缩小；像素保留硬边 |
| `恢复默认` | 按钮 | — | 恢复“游戏画面”预设，保留当前地图 |

### 3.4 菜单、对话框和状态条

`⋯` 菜单：

| 文字 | 行为 |
|---|---|
| `快捷键…` | 打开快捷键对话框；`?` |
| `隐藏面板` | 同 `H` |
| `显示调试信息` | 勾选项；显示帧时间、wasm 内存、可见区块、GPU 缓冲大小 |
| `关于与许可证` | 关于对话框：版本、AGPL-3.0-or-later、源码链接、非官方声明 |
| `源码` | 新标签打开源码仓库 |

保存图片对话框：

| 控件 | 选项 | 说明 |
|---|---|---|
| 范围 | `当前视野` / `整层` | 当前视野按画布像素；整层按 1× = 8 px/格 |
| 倍率 | `1×` / `2×` / `4×` | 1× 等于游戏截图的原生 8 px/格；不可行的倍率禁用并说明原因 |
| 尺寸 | 只读 | `宽 × 高` 和预计内存；整层 1× 为 8192×8192 |
| 文件名 | 只读 | `cu-layer-{N}-{view|full}@{scale}x.png` |
| `导出` | 按钮 | 生成 PNG；大图显示进度 |

整层导出的后处理规则：

- `当前视野`：完整应用当前 `ViewSettings`，包括泛光、调色、色阶和亮度，和屏幕画面一致。
- `整层`：保留光照和体积光，应用逐像素的调色、色阶、亮度（如果开启），但**不应用泛光**。泛光是屏幕空间效果，分块渲染会在块边界断裂；为了不出现接缝，整层导出不画泛光。
- 对话框在选“整层”时显示说明：`整层导出不包含泛光；泛光是屏幕效果，分块会在接缝处断裂。` 如果 `post.bloom` 关闭，这句话显示为灰色或省略。
- 分块导出时每块保留 1 px 重叠/边缘钳制，避免精灵采样在块边界出现缝；逐像素后处理可以在块内独立执行。
- 如果以后要在整层导出里包含泛光，只能整张单次渲染，并受 GPU 最大纹理尺寸和内存限制；本次不做。

整层导出受 GPU 最大纹理尺寸和内存限制：超过 `max_texture_dimension_2d` 或预计 RGBA 超过 512 MiB 的倍率禁用；必要时分块渲染再拼接。面板永远不进入导出图。

状态条：

- 有光标：`格 512, 803 · 石块 · 水 · 4.0 px/格 · 悬停：晶簇`
- 无光标：`格 —, — · 4.0 px/格`
- 坐标是 0 基的方块坐标，左上角为 `0, 0`；悬停对象名后可用括号显示分组。
- 右端小号 `源码` 链接始终保留；AGPL 要求网页上能找到源码。
- 帧时间、区块数、wasm 内存只在“显示调试信息”打开时出现，不放在常驻状态条。

### 3.5 键盘、鼠标、触屏

| 输入 | 动作 |
|---|---|
| `W` `A` `S` `D` / 方向键 | 平移；按住连续移动 |
| `+` / `-` | 以画面中心缩放 |
| `0` | 整层 |
| `C` | 回到导出相机位置（导出视角） |
| `L` | 切换游戏光照 / 全亮 |
| `H` | 隐藏/显示全部面板 |
| `?` | 快捷键列表 |
| `Esc` | 关闭最上层对话框/菜单；再关闭检查器；再清除选中 |
| `Ctrl+O` | 打开文件 |
| 拖动 | 平移 |
| 滚轮 | 以光标为中心缩放 |
| 双击 | 放大 |
| `Shift` + 双击 | 缩小 |
| 单击对象/方块 | 选中，打开检查器“选中” |
| 悬停 120 ms | 在显示面板开启对象悬停后，光标旁显示说明名、分组和原始名称。默认关闭，记住用户选择。同步格提示独立跟随同步可信区域开关 |
| `Alt` + 点击分组/类型 | 只看这个；再次 `Alt` + 点击恢复之前的可见性 |
| 单指拖动 | 平移 |
| 双指 | 捏合缩放 + 平移 |
| 轻点 | 选中 |
| 双击 | 放大 |

所有按钮有 `title` / `aria-label`；开关用勾选框或分段控件，不用“文字随状态翻转”的按钮。界面不出现 `world`、`player`、`scene`、`ChunkBack` 这类 Unity 术语；原始名字只放在悬停说明和检查器字段里。

### 3.6 文案规则

- 按钮写名词或动作：`打开文件`、`保存图片…`、`整层`、`导出视角`。
- 状态用选中项、勾选框或滑块表示：`游戏光照` / `全亮`，不再用“无光照/光照”按钮。
- 名称用玩家语言：`生物`、`箱子与容器`、`陷阱与危险`；不用导出分类名。
- 每个控件都有短悬停说明，说明“是什么”和“为什么禁用”。
- 中文名是查看器自己的说明名，不是游戏官方译名；未知类型先显示原始 `base_name`，并在“数据 → 未命名类型”里列出。

## 4. 分组

### 4.1 统计口径

统计来自本机第 11 轮校准导出（`calibration-round11.zip`，导出器 0.2.0，第 0–10 层各一份）。导出包和截图只在本地，不提交。

计数方法是“查看器规则下的可见根对象”：

- 只统计 `active_in_hierarchy` 为真的对象；
- 只统计自身或后代至少有一个可见绘制组件（`SpriteRenderer`、`LineRenderer`、`Light2D`、`Tilemap`）的对象；
- 子对象没有自己的规则时继承最近祖先的分组；子对象有自己的规则时（例如容器里的物品）单独计数；
- 纯文字、粒子、UI、相机、全屏覆盖层不计入分组；
- 同一层内，同一分组只计根对象，不重复计子部件。

11 层合计的主要组件（用于判断哪些类型需要规则）：

| 组件 | 数量 |
|---|---:|
| `SpriteRenderer` | 49,585 |
| `BuildingEntity` | 37,746 |
| `Light2D` | 10,943 |
| `Climbable` | 3,713 |
| `Tilemap` | 3,434 |
| `LineRenderer` | 3,369 |
| `Item` | 3,019 |
| `Openable` | 1,723 |
| `LeadbushScript` | 963 |
| `CorpseScript` | 746 |
| `SpiderHandler` | 544 |
| `CrystalBehaviour` | 551 |
| `StalactiteDropper` | 1,508 |
| `SpikeStabberScript` | 470 |
| `TraderScript` | 62 |
| `SurvivorNote` | 114 |
| `EPdaScript` | 76 |

`LineRenderer` 在旧实现里完全没有绘制；仅第 0 层就有 475 个，第 4 层 842 个，主要是生物腿、抓取草触手和绳索。分组和图层设计必须把线条当作一等内容。

### 4.2 规则表

规则按顺序匹配，先匹配先生效。匹配前先规范化 `base_name`：去掉末尾的 ` (数字)`（例如 `medcrate (1)` → `medcrate`），规则使用规范化名；类型 key 为 `组 id/规范化名`，避免不同组的同名子部件互相影响。原始名字保留在悬停说明里。组 key 用稳定的英文标识，显示名由 `src/lib/strings/zh.ts` 提供。分类规则不写在 Rust/TS 代码里，放在 `public/config/object-groups.json`，见 4.7。

| 顺序 | 分组 | 匹配 | 说明 |
|---:|---|---|---|
| 0 | 玩家 | 对象有 `player` 字段，或 `category == player` | 联机时按 `player.local` 分“我 / 其他玩家”；单机靠 `category` 匹配 |
| 1 | 植物（覆盖） | `base_name` 为 `sandvinehook`、`sandvinerope`、`mushroomrope`、`mushroomropeend`、`heatfern`、`spicevine`、`spicevineceiling`、`veinloop` | 这些是植物/藤蔓；若先看 `Climbable`/`Heater` 会被归进设施。作为显式例外放在组件规则前 |
| 2 | 笔记与文字 | `SurvivorNote`、`EPdaScript` | 放在 `Item` 前，让 `epda` 进笔记；`LoreNote` 也是笔记 |
| 3 | 商人 | `TraderScript` | 商人身体部件继承此组 |
| 4 | 尸体 | `CorpseScript` | 动物尸体也在内 |
| 5 | 生物 | `SpiderHandler`、`SpiderHandlerTBE`、`Body`（非玩家）；`base_name` 为 `frigiant`、`thornbackelder` 等 | `Body` 在玩家子树里已被第 0 条拦截 |
| 6 | 物品 | `Item` | 可携带的容器（工具箱、袋子）优先算物品，不算箱子 |
| 7 | 箱子与容器 | `Openable`、`Container` | 世界里的箱子、医疗箱、补给箱、救生舱箱 |
| 8 | 晶体与矿物 | `CrystalBehaviour`；`base_name` 含 `crystal` 或属于 `SoothingCrystal`、`OxygenCrystal`、`BloodCrystal`、`CoreCrystal`、`TurbulentCrystal`、`DigestionCrystal`、`EmissiveCrystal`、`ReliefCrystal` | 第 7 层有 2,232 个晶体；不单列会让“其他”失去意义 |
| 9 | 设施 | `Heater`、`DrillPod`、`LampScript`、`JumpPadScript`、`Climbable`、`GeyserScript`、`OilPipeScript`、`BatteryRecharger`、`ScrapEaterScript`、`BioTerminalScript`、`Talker`、`Lifepod*`；`base_name` 为 `geyser`、`lavageyser`、`reinforceddoor`、`shuttledoor`、`defibrack`、`lifepod*` | 梯子、门、加热器、钻舱、跳板、生命舱和交互终端 |
| 10 | 陷阱与危险 | `SpikeStabberScript`、`GrabberPlant`、`BearTrap`、`FanTrap`、`MineScript`、`GunmineScript`、`TurretScript`、`CeilingTurret`、`SawbladeScript`、`PistonScript`、`BarbedFence`、`StalactiteDropper`、`CactusScript`、`BloodSuckerScript`、`PusSackScript`、`LaserDroneScript`；`base_name` 为 `mushroomdropper`、`skullcrusher`、`coldpuff`、`soundcannon`、`coil` 等 | 伤害来源优先于植物/设施；`GrabberPlant`、`CactusScript` 虽然名字像植物，仍进危险 |
| 11 | 植物 | `LeadbushScript`；`base_name` 列表：`glowplant`、`wallflower`、`drybush`、`crimsonbush`、`stoneplant`、`brownshroom`、`mushlight`、`ceilingrye`、`mushroomtree`、`crimsontree`、`geotree`、`bananaplant`、`hydreed`、`sandrose`、`bouncecap`、`spicevine*`、`fungalibungali`、`glowshroom`、`mushroomplatform` 等 | `sandvine*`、`mushroomrope*`、`heatfern`、`spicevine*`、`veinloop` 已由第 1 条覆盖；`browncap` 有 `Item`，归物品；`pussack` 有 `PusSackScript`，归危险 |
| 12 | 背景墙 | `category == terrain`，`ChunkBack` 和 `chunks.json` 的背景 | 与物块地形分开；第 8 层有两层背景，按对象绘制 |
| 13 | 场景装饰 | 剩余 `BuildingEntity` 和 `category == scene` 的背景/岩石/结构零件 | 石笋、沙丘、大理石背景、结构零件等；默认开启，可整组关闭 |
| 14 | 其他 | 剩余有可见内容的根对象 | 统计里只有第 0 层 `ShuttleStarter` 和第 9 层 `DOSPAWN` 两个 |

补充：

- `Fog`、`Rain`、`BlueHeartPulseShader`、`ScreenSpaceDistortion` 仍然跳过绘制，不进入分组；导出器跳过项进“数据 → 跳过”，查看器自己跳过的对象/贴图进“数据 → 警告”，两边都带原因和数量。
- 观察者（`Observer`）不靠分组开关，按 `observer` 设置处理；它的子树和灯一起隐藏。
- 纯文字（`TMP_Text`、`TextMeshProUGUI`）不进分组，当前不绘制；以后要画名牌时再单独设计。
- `BuildingEntity` 不作为匹配条件，因为几乎每个世界对象都有它；它是“剩余 → 场景装饰”的兜底依据。
- `browncap` 有 `Item`，是物品；`pussack` 有 `PusSackScript`，是危险；两者都不在植物列表。`heatfern` 有 `Heater`，但由第 1 条显式归植物。
- 类型显示名需要一张中文表；未命名的类型先显示 `base_name`，并在“数据 → 未命名类型”里列出，供后续补全。

### 4.3 分组统计

第 0 层（砾石荒原）和 11 层合计：

| 分组 | 第 0 层 | 11 层合计 | 说明 |
|---|---:|---:|---|
| 玩家 | 1 | 11 | 每层 1 个玩家根对象；联机时拆成我/其他玩家 |
| 生物 | 79 | 631 | 第 4 层最多（135） |
| 尸体 | 139 | 746 | 动物尸体和玩家尸体 |
| 植物 | 914 | 18,806 | 沙藤、蘑菇、发光植物等；数量最大 |
| 物品 | 250 | 2,932 | 可拾取物 |
| 箱子与容器 | 159 | 1,723 | 世界容器，不含可携带容器 |
| 设施 | 504 | 3,938 | 生命舱部件、加热器、梯子、门、终端 |
| 商人 | 8 | 62 | 3 种商人 |
| 晶体与矿物 | 13 | 2,346 | 第 7 层 2,232 |
| 陷阱与危险 | 79 | 4,098 | 尖刺、捕兽夹、地雷、炮塔、坠石 |
| 笔记与文字 | 18 | 190 | 幸存者笔记、EPDA |
| 场景装饰 | 32 | 6,157 | 岩石、沙丘、背景道具 |
| 背景墙 | 256 | 2,816 | 每层 256 个 ChunkBack 根对象 |
| 其他 | 1 | 2 | `ShuttleStarter`、`DOSPAWN` |

### 4.4 各层统计

数字为各层导出里的可见根对象数；每层是独立随机样本，不是同一个世界的累计。

| 层 | 标题 | 玩家 | 生物 | 尸体 | 植物 | 物品 | 容器 | 设施 | 商人 | 晶体 | 危险 | 笔记 | 装饰 | 背景墙 | 其他 |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0 | 砾石荒原 | 1 | 79 | 139 | 914 | 250 | 159 | 504 | 8 | 13 | 79 | 18 | 32 | 256 | 1 |
| 1 | 深层砾石带 | 1 | 81 | 133 | 758 | 265 | 229 | 648 | 9 | 12 | 263 | 13 | 80 | 256 | 0 |
| 2 | 干旱沙漠 | 1 | 53 | 53 | 3,244 | 270 | 190 | 492 | 9 | 15 | 549 | 15 | 920 | 256 | 0 |
| 3 | 辐射废土 | 1 | 0 | 104 | 2,040 | 281 | 206 | 502 | 10 | 9 | 586 | 20 | 299 | 256 | 0 |
| 4 | 深林丛渊 | 1 | 135 | 72 | 3,879 | 685 | 228 | 404 | 8 | 7 | 361 | 19 | 60 | 256 | 0 |
| 5 | 覆冰断崖 | 1 | 153 | 145 | 218 | 756 | 141 | 277 | 5 | 8 | 664 | 20 | 744 | 256 | 0 |
| 6 | 真菌洼地 | 1 | 130 | 55 | 3,119 | 138 | 166 | 307 | 2 | 9 | 628 | 18 | 652 | 256 | 0 |
| 7 | 晶蚀空穴 | 1 | 0 | 16 | 4 | 163 | 225 | 379 | 11 | 2,232 | 20 | 30 | 20 | 256 | 0 |
| 8 | 地热喷口 | 1 | 0 | 29 | 447 | 103 | 179 | 413 | 0 | 13 | 476 | 37 | 2,099 | 256 | 0 |
| 9 | 必须抵达之地 | 1 | 0 | 0 | 145 | 21 | 0 | 11 | 0 | 15 | 351 | 0 | 648 | 256 | 1 |
| 10 | 猩红长阶 | 1 | 0 | 0 | 4,038 | 0 | 0 | 1 | 0 | 13 | 121 | 0 | 603 | 256 | 0 |
| 合计 | — | 11 | 631 | 746 | 18,806 | 2,932 | 1,723 | 3,938 | 62 | 2,346 | 4,098 | 190 | 6,157 | 2,816 | 2 |

统计边界：

- 第 3、7、8、9、10 层的“生物”为 0，因为这几层没有 `SpiderHandler` 类敌人；`LaserDroneScript` 被归进“陷阱与危险”，不是“生物”。如果不希望这样，阶段 2 可以把它移到生物，代价是危险组少 35 个。
- “设施”包含生命舱的独立部件（加热器、淋浴、泵、按钮），所以数量比“设施个数”大；展开到类型后可以分别关闭。
- `browncap` 有 `Item`，按物品计数；`pussack` 有 `PusSackScript`，按危险计数；两者不在植物统计里。
- “场景装饰”在第 2、8 层很大，主要是沙丘/大理石背景/热区岩石；默认开启，视觉上接近游戏原图。

### 4.5 分组交互

- 组行：勾选框表示整组开关；数量是根对象数；右侧箭头展开类型。部分类型关闭时显示半选状态。
- 类型行：中文名 + 数量；悬停显示原始 `base_name` 和匹配规则；点击切换。
- 搜索：输入中文名、英文 `base_name` 或组名，过滤类型列表；匹配的组自动展开；清空恢复。阶段 3 同时在地图上标出当前可见的所有匹配对象；清空搜索时移除标记。
- `全部显示` / `全部隐藏`：作用于当前过滤结果；无搜索时作用于所有组和类型。地形、背景墙、液体、光源有独立开关，不参与这两个按钮。
- `Alt+点击` 组/类型 = 只看这个。再次 `Alt+点击` 或 `全部显示` 恢复之前的可见性快照。触屏用行尾菜单里的 `只看这个`。
- 关闭组的语义：该组下所有对象、子对象、线条、贴图、Tilemap、光源、体积光一起隐藏。对象隐藏后，它身上的灯不会继续照亮地图。
- `光源` 总开关关闭所有 `Light2D`，但不改变环境光；想完全关闭光照用“全亮”模式。
- 观察者、其他玩家、被 mod 关掉的对象由独立设置控制，不混在分组里；但它们的对象仍属于相应分组（观察者显示时归“场景装饰”），分组关闭时同样隐藏。

### 4.6 数据缺口和后续

- 真实导出里的类型名有 `medcrate (1)`、`ladder (1)` 等重复后缀；规则匹配前去掉末尾 ` (数字)`，类型 key 用 `组 id/规范化名`，原始名字保留。
- 中文类型名需要逐项确认；未命名项在“数据”里列出。阶段 2 为所有已归类的类型提供中文说明名；无法确认的专有名词保留英文并标“待译”，不臆造官方译名。
- 规则表里没有覆盖的 `base_name` 会进“场景装饰”或“其他”；阶段 2 用第 11 轮 11 层数据跑覆盖率测试，要求“其他”每层 ≤ 20 个根对象，否则补规则。
- 组规则的匹配在 Rust 端做，保证 GPU 类型编号和界面一致；显示名在 TS 字符串文件里，测试检查每个组 key 都有中文名。

### 4.7 分组配置（JSON，不写死在代码里）

分类规则放在 `public/config/object-groups.json`。同一个文件有两个用途：

- 浏览器启动时 `fetch` 它，把文本传给 wasm；修改后刷新页面即可生效，不需要重新编译 wasm。
- Rust 用 `include_str!` 嵌入同一份文件，供 headless 测试、命令行示例和配置加载失败时的离线回退。

结构示例（只列几组，完整文件在阶段 1 提交）：

```json
{
  "version": 1,
  "groups": [
    { "id": "players", "order": 10 },
    { "id": "creatures", "order": 20 },
    { "id": "plants", "order": 120 },
    { "id": "scenery", "order": 130 }
  ],
  "rules": [
    { "group": "players", "when": { "player": true } },
    { "group": "plants", "when": { "names": ["sandvinehook", "sandvinerope", "heatfern"] } },
    { "group": "creatures", "when": { "components": ["SpiderHandler", "SpiderHandlerTBE", "Body"] } },
    { "group": "items", "when": { "components": ["Item"] } },
    { "group": "background", "when": { "category": ["terrain"] } },
    { "group": "scenery", "when": { "fallback": true } }
  ]
}
```

约定：

- `version` 目前是 1；不兼容的字段变化升版本。
- `groups[].id` 稳定；`order` 控制显示顺序；中文名不写进 JSON，放在 `strings/zh.ts`，测试保证每个组都有名字。
- `rules` 数组顺序就是匹配优先级；第一条命中的规则生效。
- `when` 里的条件全部满足（AND）；数组内部是“任一”（OR）。
- `when.player: true` 匹配玩家对象；`when.category` 匹配导出分类；`when.components` 匹配组件类型；`when.names` 匹配规范化后的 `base_name`；`when.namePrefixes` 匹配前缀；`when.fallback: true` 只能放在最后一条，兜底。
- 规则和组都拒绝未知字段，避免拼错后静默失效；解析错误显示文件名、规则序号和字段路径，地图不打开，直到配置修好。
- 类型说明名在 `public/config/type-labels.json` 中按原始类型名配置。编辑后刷新页面并打开导出即可使用；列表、搜索和悬停共用这张表。
- 仓库里另加 `config/object-groups.schema.json` 供编辑器校验（不参与运行时）；`cargo test` 用同一份 JSON 检查规则覆盖率和“其他 ≤ 20/层”。

## 5. ViewSettings

### 5.1 字段

Rust 定义（serde），TS 类型由它生成。字段名用 camelCase；所有字段有默认值，未知字段忽略，越界值在 `normalize()` 里钳制。

| 字段 | 类型 | 默认 | 界面 | 说明 |
|---|---|---|---|---|
| `lighting` | `"game" \| "unlit"` | `game` | 显示面板分段 | 游戏光照 / 全亮 |
| `ambientBoost` | `f32` 0–1 | `0` | 暗部提亮滑块 | 加到环境光；0.7 = 游戏 `fullbright` |
| `lightIntensity` | `f32` 0–2 | `1` | 高级滑块 | 点光/体积光总倍率 |
| `post.enabled` | `bool` | `true` | 后处理勾选框 | 调色/泛光/色阶总开关 |
| `post.colorGrading` | `bool` | `true` | 高级 | 群系 LUT |
| `post.bloom` | `bool` | `true` | 高级 | 泛光 |
| `post.bloomIntensity` | `f32` 0–2 | `1` | 高级 | 导出泛光强度的倍率 |
| `post.posterize` | `bool` | `true` | 高级 | 色阶 |
| `post.posterizeSteps` | `u32 \| null` | `null` | 高级数字输入 | `null` = 跟随导出值（通常 124）；改动后写具体值 |
| `post.brightness` | `f32 \| null` | `null` | 高级滑块 | `null` = 跟随导出值（通常 0）；改动后写具体值 |
| `liquids.enabled` | `bool` | `true` | 分组“液体” | 液体总开关 |
| `liquids.settle` | `bool` | `true` | 高级 | 是否在 CPU 上沉降 |
| `liquids.shading` | `"game" \| "flat"` | `game` | 高级分段 | 游戏着色器 / 纯色 |
| `wallhole` | `"viewport" \| "layer" \| "flat"` | `viewport` | 高级下拉 | 墙洞天空画法 |
| `wwmr` | `"native" \| "perPoint" \| "off"` | `native` | 高级下拉 | 第 9 层跟随光画法 |
| `inactiveObjects` | `"asGame" \| "asExported"` | `asGame` | 高级下拉 | `inactive_by` 对象按游戏状态/导出原样 |
| `otherPlayers` | `bool` | `true` | 高级（联机） | 显示其他玩家 |
| `objectSource` | `"all" \| "hostSynced" \| "local"` | `all` | 高级（仅客户端导出） | 按来源过滤 `world` 分类物体；见 7.6。主机/单人导出忽略此字段 |
| `hostSyncedOverlay` | `bool` | `false` | 高级（仅客户端导出） | 用叠加层标出主机同步的物体；见 7.6 |
| `observer` | `"auto" \| "show" \| "hide"` | `auto` | 高级下拉 | 观察者 |
| `terrain` | `bool` | `true` | 分组“地形” | 物块 |
| `backgroundWalls` | `bool` | `true` | 分组“背景墙” | ChunkBack / chunks.json 背景 |
| `lights` | `bool` | `true` | 分组“光源” | 所有 Light2D |
| `groups` | `{ [groupKey]: bool }` | 全部 `true` | 分组列表 | 缺省视为 true |
| `types` | `{ [typeKey]: bool }` | 全部 `true` | 类型列表 | key 为 `组 id/规范化 base_name`；缺省视为 true |
| `background.followExport` | `bool` | `true` | 高级 | 背景色跟随导出 |
| `background.color` | `[u8; 3]` | 导出背景色 | 高级颜色选择 | 仅在 `followExport=false` 时使用 |
| `minification` | `"smooth" \| "pixel"` | `smooth` | 高级分段 | 缩小时的过滤方式；放大始终最近点 |
| `syncOverlay` | `bool` | `false` | 检查器“联机与模组” | 同步可信区域叠加层 |
| `showPlayerNames` | `bool` | `true` | 检查器“联机与模组” | 默认显示真名；可切换匿名。`localStorage` 不可用时默认 `false` |

`localStorage` 包装对象另有 `version` 用于迁移；`ViewSettings` 本身不重复存版本。以后加“高亮某种方块”时只新增 `highlightBlock: Option<u16>` 和一个新图层，不改其他图层。

### 5.2 单一状态

- Rust 的 `ViewSettings` 是唯一结构定义；TS 类型用 `ts-rs` 生成到 `src/lib/generated/ViewSettings.ts`，CI 检查生成文件是否最新。
- 界面只持有一份 `ViewSettings` store。任何控件改动先改 store，再调用一次 `viewer.apply(settings)`；wasm 不保存界面状态副本。
- `apply` 做三件事：钳制/规范化；更新 GPU 位集和 uniform；按需重建只有设置相关的少量数据（例如液体沉降）。不重建整个场景。
- 旧的 `setLighting`、`setFullbright`、`setLayers` 删除；`ViewSettings` 覆盖它们。
- 预设也是 `ViewSettings` 值，不额外维护一套状态。
- `localStorage` 键 `cu-world-map:view-settings:v1`，保存 `{ version, presetKey, settings }`；载入时校验、补默认值、钳制。`presetKey` 只用于显示“基于 X”，不参与渲染。

### 5.3 控件映射

每个字段至少有一个控件；阶段 2 的验收会逐项走查：

- 显示面板主区：`lighting`、`ambientBoost`、`post.enabled`、`terrain`、`backgroundWalls`、`liquids.enabled`、`lights`、`groups`、`types`。
- 高级：`lightIntensity`、`post.*`、`liquids.settle`、`liquids.shading`、`wallhole`、`wwmr`、`inactiveObjects`、`otherPlayers`、`observer`、`background`、`minification`；`objectSource`、`hostSyncedOverlay` 只在客户端导出出现。
- 检查器“联机与模组”：`syncOverlay`、`showPlayerNames`。
- 预设和恢复默认只改 `ViewSettings`，不改文件或视图相机。

## 6. 预设

预设是完整的 `ViewSettings` 值；选中后覆盖当前设置。之后手动改任一字段，下拉显示 `自定义（基于 X）`，`X` 是最近一次选中的预设。`恢复默认` 等于重新选“游戏画面”。

| 字段 | 游戏画面（默认） | 全亮地图 | 看清暗处 | 只看地形与结构 |
|---|---|---|---|---|
| `lighting` | game | unlit | game | game |
| `ambientBoost` | 0 | 0（禁用） | 0.7 | 0.2 |
| `lightIntensity` | 1 | 1 | 1.3 | 1 |
| `post.enabled` | true | false | true | true |
| `post.colorGrading` | true | false | true | true |
| `post.bloom` | true | false | true（强度 0.6） | true |
| `post.posterize` | true | false | true | true |
| `post.brightness` | 导出值 | 0 | 0.25 | 导出值 |
| `liquids` | game + settle | flat + settle | game + settle | game + settle |
| `wallhole` | viewport | flat | viewport | viewport |
| `wwmr` | native | off | native | native |
| `inactiveObjects` | asGame | asGame | asGame | asGame |
| `otherPlayers` | true | true | true | true |
| `observer` | auto | auto | auto | auto |
| 地形/背景墙/液体/光源 | 全开 | 全开 | 全开 | 全开 |
| 分组 | 全开 | 全开 | 全开 | 玩家、箱子与容器、设施、晶体与矿物、背景墙开；生物、尸体、植物、物品、商人、危险、笔记、装饰关 |
| `background` | 跟随导出 | 跟随导出 | 跟随导出 | 跟随导出 |
| `minification` | smooth | smooth | smooth | smooth |

选择“全亮地图”时同时关闭后处理，是为了让颜色等于贴图原色；用户仍可在高级里重新打开调色/色阶。选择“看清暗处”使用游戏 `fullbright` 的位置（+0.7），再稍微提高点光强度和亮度。

## 7. 检查器

检查器默认收起。四个标签：

- `本层`：当前层信息。
- `选中`：点选的对象或方块。
- `数据`：文件、计数、警告、跳过、渲染参数。
- `联机与模组`：只在导出含 `multiplayer`、`mods.json` 或 `sync.json` 时显示。

### 7.1 本层

| 区块 | 内容 |
|---|---|
| 标题 | `第 N 层 · 标题`；`override` 不为 `None` 时加徽标（教程/调试） |
| 基本信息 | 地图尺寸、区块尺寸、导出器版本、游戏版本、Unity 版本、导出时间、导出耗时、格式版本 |
| 跑局 | `isMercRun`、`unchippedMode`、`lineOfSight`、`totalTraveled`、`endlessLoops`、`runSettings` 的键值表 |
| 层修饰 | 修饰列表：类型 + 字段；没有时显示“无” |
| 环境 | 温度、温度偏移、雾量、强制雨、特殊光、地震、重力、背景色、天空材质 |
| 时间 | 生成后时间、本层用时、地震时间、真实用时、辐射线位置 |
| 玩家/芯片 | 对象 id、角色类型、位置；芯片位置 |
| 相机 | 位置、正交尺寸；按钮 `定位到导出视角`（同 `C`） |
| 警告 | 有警告时显示 `N 条警告` 按钮，跳到“数据 → 警告” |

### 7.2 选中

对象：

- 名称、`base_name`、`path`、对象 id、类别、分组/类型、位置、旋转、缩放、区块、`chunk_active`、`active_self`、`active_in_hierarchy`、`inactive_by`、`player`（索引/是否本地）、`net_synced`、`in_container`。
- 组件列表：类型、`enabled`；已知组件给摘要（SpriteRenderer 的 sprite/颜色/排序，LineRenderer 的点/宽度/颜色/贴图，Light2D 的类型/颜色/强度/半径，TMP 的文本），其余给可折叠 JSON 树。
- 贴图预览：从图集裁出；缺失时显示 `无贴图` 并链接到“数据 → 警告”。`texture_runtime` 为真时加 `运行时纹理` 徽标。
- 操作：`只看这个类型`、`复制坐标`、`在地图定位`。
- 如果点击处有多个对象，显示“命中列表”（从上到下），点击其中一项切换选中。

方块：

- 坐标、方块 id、名称、`block_info`、旋转/镜像、损伤、液体类型/值、区块。
- 名称来自 `palette.tiles[id].block_info.name`；缺失时显示 `#id（无名称）` 并计入警告。
- `block_info` 和液体字段用折叠 JSON 树。

空状态：`点击地图上的物体或方块查看详情`。悬停不打开检查器，只在光标旁显示短提示。

### 7.3 数据

| 区块 | 内容 |
|---|---|
| 文件 | `manifest.files` 的路径、字节数、计数、是否存在；压缩/解压总大小 |
| 计数 | 区块、对象、Tilemap、精灵、精灵 PNG、placement、液体种类/格数、实心方块、调色板、材质、贴图、额外变换、损伤 |
| 警告 | `manifest.warnings` + 查看器警告（缺贴图、未知 `texture_mode`、未知液体着色器、图集满、缺失文件）；按来源和原因分组，可复制 |
| 跳过 | 导出器 `skipped.json` 的 `counts`、`samples`、`errors`（前 500 条 + 总数）；查看器跳过的对象/贴图单独列出；按原因折叠 |
| 渲染参数 | `has_render`、衰减表、后处理配置/组件、视图设置、屏幕滤镜、额外精灵；缺失项标红 |
| 未命名类型 | 没有中文名的 `base_name` 列表和数量 |
| 调试 | 只有菜单打开“显示调试信息”时出现：帧时间、wasm 内存、可见区块、GPU 缓冲大小 |

### 7.4 联机与模组

只有 `multiplayer != null`、`mods.json` 存在或 `sync.json` 存在时显示；否则标签隐藏。

联机：

- 身份：`主机` / `客户端` / `专用服务器` / `离线（Together 已启用）`；Together 版本；是否匿名。
- 玩家表：编号、名称（默认显示真名；设置能持久化时保持这个默认；可切换 `Player N`）、本地/主机徽标、角色类型、坐标、存活；`body_frozen` 为 true 时加徽标 `远处，已冻结`，悬停说明 `姿势和灯是离开视野时的状态，位置仍在更新`，为 false 或 null 时不显示；点一行在地图上定位。切换到匿名时提示“导出可能含他人名字，分享截图前请确认”。
- 计数：玩家数、`net_synced_objects`、`lookups_missing`，以及 `inactive_by_counts` 逐项：`chunk_sleep` 远处休眠、`cull_world` 视野剔除、`wallhole_zones` 墙洞；未知取值显示原文。旧的 `chunk_sleep_objects` 不再单独显示；`chunk_sleep` 的计数取 `inactive_by_counts.chunk_sleep`。
- 物体来源（仅客户端导出）：分别显示主机同步和本地生成的对象数；见 7.6。
- 说明：`Together 为性能关掉了 N 个对象；查看器默认按游戏状态显示。` `N` 为 `inactive_by_counts` 各项之和；不写“远处”，因为视野剔除和墙洞不全在远处。

模组：

- `cucorelib`：版本、方块/液体/建筑/结构数量、`lookups_missing`；模组液体的 `display_color`/`display_name`。
- `custom_structures`：版本、结构表（id、尺寸、各层生成数）、`world_layer`（标题/源文件）或“无”。
- 选中模组内容时显示 `模组内容` 徽标和来源。

同步可信度（仅客户端导出）：

- 角色、`sync_chunk_tiles`、网格大小、`log` 状态（`installed` / `missing` / `failed` / 无）、`region_now`。
- 客户端同步助手：`tiles.map_sync` 为 null 时不显示这一行；否则显示版本、状态（中文）、请求区域数、收到的块数、确认块数（`confirmed_seconds_ago` 中非 null 的格子数）。状态映射：`off` 关闭、`waiting` 等待、`running` 运行中、`idle` 空闲，`stopped: …` 显示 `已停止：…`，`failed: …` 显示 `失败：…`。
- `checked_seconds_ago` 已合并 Together 自己的核对和助手的确认，每块取较新的一次。
- 勾选框 `显示同步可信区域`，对应 `ViewSettings.syncOverlay`。
- 主机导出没有 `sync.json`，显示说明：`主机导出没有同步可信度数据；客户端导出的数据只描述导出时点。`

### 7.5 同步可信区域叠加层

这是图层抽象的第一个实际例子：新增 `SyncTrustLayer` 和 `ViewSettings.syncOverlay`，不改其他图层。

数据来自 `sync.json.tiles.checked_seconds_ago[cx][cy]`，每个格子是 `sync_chunk_tiles × sync_chunk_tiles` 个方块（本机样本为 32×32 格）。颜色和图例：

| 状态 | 颜色 | 图例 |
|---|---|---|
| 0–10 秒内检查过 | 绿色，填充 0.22 / 边框 0.7 | `10 秒内` |
| 10–60 秒 | 黄色，填充 0.22 / 边框 0.7 | `1 分钟内` |
| 超过 60 秒 | 蓝灰色（非警示），填充 0.18 / 边框 0.5 | `更早核对` |
| `null`（本层未检查） | 灰色，填充 0.08 / 边框 0.3 | `未检查` |
| `region_now` 当前检查区域 | 强调色虚线边框，2 px | `当前检查范围` |

本机 round14 客户端第 0 层样本：1024 个同步格，220 个有检查时间；其中 64 个 ≤10 秒、16 个 10–60 秒、140 个 >60 秒，804 个 `null`；`region_now` 是 8×8 格。阈值 10 秒/60 秒是按 Together 每秒核对设计的；助手大约每 5 分钟复查一次，开着助手时大部分格子会落进“更早核对”。“更早核对”不是警示色：间隔长只表示距上次确认更久，不代表数据不可信。悬停显示具体秒数和来源：`map_sync.confirmed_seconds_ago` 有值即为助手确认，否则按 Together 自己的核对时间；`checked_seconds_ago` 每格取两者中较新的一次。

叠加层在所有对象和体积光之后、后处理之前绘制，使用世界坐标，不随缩放改变粗细（边框按屏幕像素计算）。`log` 不是 `installed` 时只画 `region_now` 虚线，图例显示 `无法判断检查时间`。透明度可在设置里调吗？本次固定；如果用户需要，以后加 `syncOverlayOpacity`。

### 7.6 客户端导出的物体来源

只在 `multiplayer.role` 为 `client` 的导出里区分物体来源。主机导出和单人导出不显示这两个控件，也绝不能用 `net_synced` 过滤：主机导出约 7000 个物体里只有 35–52 个带 `net_synced`，按它过滤会几乎清空画面。

- 两种来源：主机同步（`world` 分类里 `net_synced: true` 的物体）；本地生成（`world` 分类里不带 `net_synced` 的物体）。其他分类不参与这个过滤。
- 默认 `objectSource = all`，按客户端看到的样子显示，不区分来源。
- `objectSource` 只看一种来源；`hostSyncedOverlay` 在主机同步物体上画 1 px 强调色描边（按屏幕像素），不改变对象颜色。
- 控件文字用 `全部` / `本地生成` / `主机同步`，不用“未核对”“不可信”；主机同步是正常状态，不是警告。
- 过滤只影响对象实例；地形、液体、背景墙不受影响。灯跟随所属对象，对象被过滤时灯一起消失。
- 检查器“联机与模组”显示两种来源的对象数；叠加层打开时图例说明描边表示“主机同步”。
- 两个字段走 `ViewSettings`，和其他设置一样保存到 `localStorage`；切换来源只更新对象可见位集，不重建场景。

## 8. 参考

| 工具 | 借鉴 | 不照搬 |
|---|---|---|
| [TerraMap](https://terramap.github.io/about.html) | 搜索方块/物品并 `Find Next`/`Highlight All`；预设集合；宝箱悬停；游戏内坐标；整层 PNG | 不复制 Terraria 素材、图标或代码 |
| [BlueMap](https://bluemap.github.io/) / [Dynmap](https://dynmap.wiki.gg/wiki/Features) | 全窗口 WebGL 地图、悬浮控件、标记/图层分类、坐标显示 | 不引入 3D 透视和服务器端瓦片 |
| [Chunkbase](https://www.chunkbase.com/apps/seed-map) | 全屏地图 + 少量常驻控件；种子/版本放在设置里 | 不做种子输入（游戏没有种子） |
| [noitamap](https://noitamap.com/) | 超大地图的深度缩放；侧栏分类图标；简洁浮层 | 不复制图标和关卡数据 |
| [Map Genie](https://mapgenie.io/) | 分类列表带数量、全部显示/隐藏、单项开关、搜索 | 不做账号、收藏和社区标记 |
| Figma / Photoshop 图层面板 | 可展开分组、眼睛图标、半选状态、`Alt+点击` 单独显示 | 不做图层顺序编辑 |
| Google 地图 | 右下角缩放、最少常驻信息、状态条坐标 | 不做街景/路线 |

具体落到本设计：

- TerraMap 的“搜索类型 → 高亮全部位置”在阶段 3 扩展到地图；匹配范围沿用阶段 2 的对象类型搜索和分组过滤。
- BlueMap/Dynmap 的“全屏 + 悬浮控件”是布局基础；地图不引入 3D。
- Map Genie 的分类数量/全部开关直接对应第 4 节。
- Figma 的 `Alt+点击` 对应“只看这个”，图层眼睛对应分组/类型勾选框。
- Google 地图的缩放位置对应右下角 `+`/`−`，状态条只放坐标和缩放。

## 9. 架构约束（阶段 1 实现）

这些约束决定界面能怎样改；阶段 1 按任务说明第 4、5 节实现。

### 9.1 一份文档模型

- `crates/core` 增加 `Document`：`manifest`、`world`、`palette`、`chunks`、`objects`、`tilemaps`、`liquids`、`materials`、`sprites`、`textures`、`mods`、`sync` 一次解析。
- `summary` 和 `scene` 都从 `Document` 取数据；删除重复结构定义和重复 JSON 解析。
- zip 只保留一份字节；解码后的图片只保留进图集/纹理的内容，解析完释放原始条目。
- 大体量数据（精灵 PNG、贴图）按需解码，但同一次打开只解码一次。

### 9.2 类型编号和过滤

- 每个实例带 `type_id: u16`、`object_id: u32`、`group_id: u8`。
- 场景构建时建立类型注册表：`(group_key, type_key)` → `type_id`；`type_key` 是规范化 `base_name`。
- GPU 侧两个位集：组可见位集、类型可见位集；可选对象位集用于“按导出原样”、其他玩家、观察者等对象级过滤。
- `apply(settings)` 只更新位集/uniform；不重建实例缓冲。位集更新的目标 <16 ms。
- 着色器用 `type_id` 查位集；被过滤的实例在片元/顶点阶段丢弃，不产生绘制。
- 拾取使用同一套可见性判断，保证悬停/点选和画面一致。

### 9.3 图层

`MapLayer` 统一接口：构建数据、按设置决定是否启用、绘制、可选拾取。渲染器按固定顺序持有图层：

1. 背景/底色
2. 区块背景
3. 墙洞天空
4. 物块之下的对象
5. 物块之下的液体（按排序值分组）
6. 地形物块
7. 物块之上的液体（按排序值分组）
8. 物块之上的对象
9. 体积光
10. 同步可信区域叠加层
11. 以后的高亮/选中叠加层

液体可以先渲染到离屏纹理再合成，这是实现细节，不是单独的图层。物块上下由每种液体的排序键与物块排序键比较决定，不再用一个全局布尔值。后处理（泛光、调色、色阶）不是地图图层，在所有图层之后执行。

### 9.4 拾取

- CPU 端按区块建空间索引；对象按绘制包围盒插入重叠的区块。
- `pick(screenX, screenY)` 返回：该格方块 + 液体 + 从上到下的对象列表（id、名称、分组、类型）。
- 地形和液体是 O(1) 查格；对象只查所在区块的短列表，按绘制排序。
- 悬停节流到 `requestAnimationFrame`；点选持久化。

### 9.5 不卡界面

- 先测打开各层真实导出的耗时。CPU 解析+建场景超过 300 ms 时，把解析和建场景移到 Web Worker；worker 里另开 wasm 实例，返回可 transfer 的缓冲区，主线程只上传 GPU。
- 进度按 `读取 → 解压 → 解析 → 准备贴图 → 建场景 → 上传 GPU` 显示；能取消时提供取消。
- 未超过 300 ms 时保留主线程实现，避免无收益的复杂度；测量结果写进阶段 1 回报。

### 9.6 常量与帧

- 标志位、uniform 布局、实例布局由 Rust 生成一段 WGSL 前缀，拼到每个着色器前面；Rust 和 WGSL 不再各写一份。
- `draw()` 返回“已呈现/跳过（原因）”；只有成功呈现才清除 JS 的 `dirty`。画布丢失/超时/被遮挡时重新标记，下一帧再画。
- 所有着色器加 `naga` 解析测试；CI 里跑 `cargo test`、`cargo clippy -D warnings`、Vitest、Biome、`pnpm check`。

### 9.7 渲染正确性清单

阶段 1 必须逐项完成并在回报里写验证方式：

1. `LineRenderer`：每段一个四边形，宽度/颜色沿长度渐变，`texture_mode` 和 `main_texture`；贴图缺失时纯色 + 警告。塌缩线（所有点重合）不画并计数。
2. `inactive_by`：默认按游戏状态重新计算 `active_in_hierarchy`；设置可切“按导出原样”。对照私有渲染器 `visibility.py` 的 `wake_mod_sleep`。
3. `player`：支持隐藏其他玩家（`player.local == false` 的子树和灯）。
4. 光源、Tilemap、体积光跟随所属对象可见性；观察者子树里的灯一起隐藏。
5. “暗部提亮”滑块映射为环境光增加 0–1.0；游戏 `fullbright` 在 0.7；全亮模式禁用。
6. 液体噪声的屏幕尺寸：游戏在 1920×1080、`pixelate` 开启时按 640×360 渲染、视野 80×45 格，所以 80×45 是游戏参考视野。地图没有单一相机，按 80×45 世界单位固定平铺；在代码注释和文档里写明这个限制。
7. 液体按各自排序值分别放在物块之上/之下。
8. 液体沉降的额外规则（y ≤ 2 删除、1 号和 2 号上下相邻合并）目前只出现在私有渲染器的 `liquids.py`，README 说它是 `FluidManager.SimulationStep` 的移植。阶段 1 没有拿到独立的游戏源码证据，因此**删除了这两条额外规则**，只保留下落和左右扩散；如果以后拿到反汇编/源码证据再加回。
9. 所有静默回退计入警告：调色板缺贴图、对象缺贴图、线缺贴图、未知液体着色器、未知 `texture_mode`、图集满、缺失文件。
10. 缩小时加 mipmap；`minification=smooth` 用线性 mipmap，`pixel` 用最近点；放大始终最近点，保持像素画。
11. 0.3.0 的 `mods.json`、`sync.json`、`multiplayer`、`player`、`inactive_by`、`net_synced`、`texture_runtime` 都读入检查器；0.3.1/0.3.2 新增的 `inactive_by_counts`、`players[].body_frozen`、`tiles.map_sync` 同样读入。`sync.json` 另有叠加层。

### 9.8 前端拆分

阶段 2 拆成：

```
src/App.svelte                 壳、文件加载、对话框编排
src/lib/components/MapCanvas.svelte
src/lib/components/TopBar.svelte
src/lib/components/DisplayPanel.svelte
src/lib/components/GroupList.svelte
src/lib/components/Inspector.svelte
src/lib/components/InspectorLayer.svelte
src/lib/components/InspectorSelection.svelte
src/lib/components/InspectorData.svelte
src/lib/components/InspectorMultiplayer.svelte
src/lib/components/StatusBar.svelte
src/lib/components/ZoomControls.svelte
src/lib/components/DropOverlay.svelte
src/lib/components/ExportDialog.svelte
src/lib/components/ShortcutsDialog.svelte
src/lib/components/AboutDialog.svelte
src/lib/stores/viewer.ts
src/lib/stores/settings.ts
src/lib/stores/inspector.ts
src/lib/strings/zh.ts
```

界面文字集中在 `strings/zh.ts`；分组 key、字段名不写中文。所有组件用 `ViewSettings` store，不各自维护副本。`App.svelte` 目标在 200 行以内，只做编排。

## 10. 性能和验收

- 现状（README 本机测量）：第 0 层首屏 1.19 s，第 9 层 1.26 s；wasm 线性内存 107/116 MiB；wasm 1.40 MB（gzip 433 KB）；1 秒内 20 次滚轮缩放 119 帧。
- 阶段 1 目标：打开 10 MB 级导出到首帧 ≤1.5 s；CPU 解析+建场景 ≤300 ms，否则进 worker；设置变更到画面 ≤16 ms（只更新位集）；交互保持 60 fps。
- 阶段 1 回报要给出：读取/解压/解析/贴图/建场景/上传各步骤耗时、wasm 体积、内存、首屏。
- 金样图测试：合成导出 + headless 渲染，覆盖光照、调色、泛光、液体、线条、过滤；允许小误差；图提交到仓库（合成数据，不含游戏素材）。
- 真实导出只在本地和私有渲染器参考图对比，结果写回报，不提交图片。
- 单元测试：分组规则（优先级、继承、solo）、`ViewSettings` 两端一致、拾取、`inactive_by`、液体排序、液体沉降规则、线贴图模式。
- 保存图片：当前视野与屏幕一致；整层分块拼接无接缝、不含泛光、逐像素后处理正确；不可行倍率禁用并给出原因。
- CI：`cargo test`、`cargo clippy --workspace --all-targets -- -D warnings`、`pnpm test`、`pnpm check`、`pnpm lint`、构建。
- `.gitattributes` 统一 LF，修正现有 CRLF 文件。

## 11. 与任务说明不一致的地方

1. **新增“晶体与矿物”组**。任务说明的初稿没有这一组；第 7 层有 2,232 个晶体对象，若都进“其他”，分组列表会失去意义。规则用 `CrystalBehaviour` + 名称匹配。
2. **新增“场景装饰”组**。任务说明初稿把不匹配项归“其他”；第 2 层有 920 个、第 8 层有 2,099 个装饰根对象。单列“场景装饰”后，“其他”每层只剩 0–1 个。场景装饰默认可整组关闭。
3. **可攀爬植物和热蕨优先于 `Climbable`/`Heater`**。`sandvinerope`、`spicevine`、`veinloop` 等有 `Climbable` 组件，按“先组件后名称”会进设施；第 2 层仅 `sandvinerope` 就有 1,034 个。设计把它们作为显式例外归植物，设施数量从 1,535 降到 492（第 2 层）。这是对“先看组件类型”的显式例外，理由是可读性。
4. **“光源”不作为计数组**。任务说明把它列在分组表里；但灯属于对象，单独计数会重复。设计改为：灯跟随所属对象的组，另设总开关；分组数量不包含灯。这样“关掉玩家，玩家的灯也关掉”才成立。
5. **EPDA 归“笔记与文字”，可携带容器归“物品”**。两者都有 `Item` 组件；规则顺序决定归属。设计把 `EPdaScript` 放在 `Item` 前，把 `Container` 放在 `Item` 后。这样 `epda` 是笔记，工具箱是物品。
6. **暗部提亮滑块范围 0–100% 对应环境光 +0–1.0，游戏 fullbright 在 70%**。任务说明只写“标出 +0.7”；为了让滑块能比 fullbright 更亮一点，上限设为 +1.0，刻度在 0.7。若希望上限就是 +0.7，可改为 0–70%。
7. **玩家名默认显示真名（可持久化时）**。`format.md` 建议消费者提供 `Player N` 选项；设计保留匿名开关，但默认显示真名，因为设置会保存在浏览器里，用户的选择能延续。`localStorage` 不可用时默认匿名，避免一次性的选择被误认为已保存。截图分享前提示可切换匿名。
8. **保存图片的整层倍率受限，整层不含泛光**。整层 1× 是 8192×8192；2× 是 16384×16384，4× 超出常见 GPU 纹理上限。设计按 `max_texture_dimension_2d` 和 512 MiB RGBA 预算禁用不可行倍率；当前视野可到 4×。整层分块导出保留光照和逐像素后处理，但不画泛光，避免块边界接缝；对话框会明确说明。
9. **“其他”只统计有可见内容的根对象**。纯文字、粒子、UI、全屏覆盖层不算分组；它们进“数据 → 跳过”。这样“其他”不会因为 `WatchText` 之类的对象膨胀。
10. **中文类型名是查看器说明名**。任务说明要求类型显示名用中文；设计为所有已归类类型提供中文说明名，但无法确认的专有名词保留英文并标“待译”，不冒充游戏官方译名。原始 `base_name` 始终在悬停说明里。
11. **阶段 0 不产出界面截图**。本阶段只有设计稿和本地统计；截图在阶段 2 实现后补。

## 12. 已确认的决定（2026-11-30）

用户确认：

1. 新增“晶体与矿物”“场景装饰”两组：同意。
2. 可攀爬植物归“植物”而不是“设施”：同意。
3. 其他玩家默认显示；名称默认显示真名，前提是设置能保存到浏览器。`localStorage` 不可用时默认匿名（`Player N`），避免一次性的选择被误认为已保存。
4. 暗部提亮上限 +1.0，游戏 `fullbright` 刻度在 70%：同意。
5. 全亮预设默认关闭后处理：同意。
6. 整层导出默认只开放 1×；整层导出不含泛光：同意。

另外确认：分类规则不能写死在代码里，放在 `public/config/object-groups.json`，见 4.7；修改后刷新页面生效，不需要重新编译 wasm。

下一步进入阶段 1：架构、渲染正确性修正和测试；界面暂时沿用旧布局。
