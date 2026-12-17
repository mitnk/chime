# 五笔 86 输入（`wubi86` / `wubi-pinyin`）

- **分支：** `wubi`，基于上游 `tyrchen/chime` 的 `main`
- **状态：** Stage-1 解码、CLI、macOS 设置项可用；可打包发布；iOS 未接入
- **日期：** 2026-12-17

---

## 0. 许可证与发布策略

- 引擎与应用代码来自 Chime，**MIT OR Apache-2.0**（根目录 `LICENSE-MIT`、`LICENSE-APACHE`、`NOTICE`）。
- 五笔码表 `data/wubi86/wubi86.dict.yaml` 来自 Rime `rime/rime-wubi`，**LGPL-3.0**（`data/wubi86/LICENSE`、`AUTHORS`、`NOTICE.md`）。本分支只保留上游原始码表，不再并入未声明许可证的极点/QQ 条目。
- 第三方署名见根目录 `NOTICE`。
- `make macos-bundle` / `make macos-lite-bundle` / `make local-pkg` / `make release-artifacts` / `make release-notarize` 都会内置 `wubi86.imedict`，并在 `.app` 内附带 `Contents/Resources/NOTICE` 与 `Contents/Resources/Licenses/`（MIT/Apache/LGPL 许可证文本、`AUTHORS-Wubi86`、`NOTICE-Wubi86.md` 和对应源码 `wubi86.dict.yaml`）。
- 本分支可以独立发布 / 打 tag；`origin` 指向上游 `tyrchen/chime`，发布前确认使用自己的 fork remote / tag，避免误推到上游。
- 本地 `make local-pkg` 产物仍是 ad-hoc 签名、`.pkg` 未签名/未公证；正式渠道发布走 `make release-notarize`（Developer ID 签名 + 公证 + stapling）。

---

## 1. "拼音输入法上的五笔扩展"是什么意思

上游 Chime 的定位是 **"100% 离线 Apple Silicon 神经中文 *拼音* 输入法"**。几乎所有核心设计都以拼音为前提：

| 上游组件 | 拼音前提 | 五笔下的状态 |
|---|---|---|
| `crates/phonetics` 音节代数、模糊音、双拼映射 | 输入是拼音 | 五笔不用。`wubi-pinyin` 的拼音回退轨仍然用 |
| 噪声信道 `P_channel(X\|Y)` | 读音 → 字 | 五笔码表是另一个**确定性信道**（形 → 字），由数据给出 |
| Route A（Metal 束搜索 + `TokenPinyinIndex` 约束） | 每个 token 有拼音跨度 | **不可用**。五笔模式恒为 `RouteADispatch::NotEligible` |
| Stage-2 重排、LoRA 卡带、Tier-2 | 只打分，不依赖读音 | 仍会作用于候选列表（这正是 `jq`+左文时 晚 被挤下去的原因，见 §6） |
| 基准集、论文、官网指标 | 全是拼音 | 五笔不进官方指标；只有本地 `benchmarks/wubi_smoke.tsv` |
| 产品名 "Chime 拼音"、输入源名 | — | 不改名。设置里 "拼音方案" 改为 "输入方案" |

所以这个分支是**扩展**，不是重构上游：

- 拼音是一等公民，五笔是并列的可选方案。
- 五笔只走 Stage-1（纯 CPU 词图）。不训练、不蒸馏、不需要 GPU。
- 上游的神经能力只当"可选打分器"复用，不为五笔改模型。

---

## 2. 遵循的 Chime 原则

对照 `AGENTS.md` 与上游 Chime 的设计哲学。

### 哲学 1 · 输入机制与语言模型分离 → 码表即信道

- 五笔规则不写进代码。码表（一/二/三级简码、全码、词组码）全部是**数据**，由 `parse_wubi_rime_yaml` 导入。识别码一旦写错，就会悄悄污染整张表。
- 码表条目用保留 id `1024..=1048` 存进同一个 `.imedict`，与拼音 `0..~420` 不冲突。`insert_code_word` 不写 `skeleton_map`，五笔码不会被当成拼音简拼。
- 不为五笔重训或微调任何模型。

### 哲学 2 · 快路径不等慢路径

- 纯五笔每次按键几十微秒（实测 `j` 45 µs，`khlg` 78 µs）。
- `wubi-pinyin` 多跑一条拼音轨，单键码约 5–7 ms，与全拼同量级。
- Route A 对五笔直接 `NotEligible`。CLI 的 `--route-a` 拒绝五笔，`bench --route-a` 遇五笔行退回 Stage-1。

### 哲学 3 · 有界操作

- `chime_wubi::probe_lengths`：整串 ≤ 4 键时探测 1..=4 长度，否则只探测完整 4 键码。每个位置最多 4 条边，没有拼音音节栈那样的组合爆炸。
- 每码最多读 24 条（`WUBI_LOOKUP_LIMIT`）。置顶查询另取 64 条（`PIN_LOOKUP_LIMIT`，最大可打码桶 45 条），每个缓冲区只查一次。

### 哲学 4 · 一切可降级

- 没有 `wubi86.imedict`：五笔轨没有候选，`wubi-pinyin` 退化成纯拼音，键盘不崩。
  - 已知不足：这是**静默降级**，没有任何提示（可检查 `.app/Contents/Resources/wubi86.imedict` 与 `~/Library/Application Support/Chime/dicts/`）。
- 码表来源两处，都可缺省：`.app/Contents/Resources/wubi86.imedict`（随包内置）和 `~/Library/Application Support/Chime/dicts/`。两处同时存在时查询会去重，无副作用。

### 哲学 5 · 键盘与语音共享记忆

- 五笔上屏照常写 `user_store.db`。key 是原始按键（如 `jq`）。
- Reading-keyed 学习数据按 `HabitFamily` 分开：`MatchKind::Shape` 的五笔上屏记到 `Wubi`，其余（全拼/双拼/`wubi-pinyin` 回退轨/语音）记到 `Pinyin`。`user_habits` 与 `negative_feedback` 都多一列 `family`（老库自动迁移为 `family = 0` Pinyin），自造词、个人实体与撤销同样按 family 隔离；只有按词面记的 App 亲和与用户二元仍共用。这样五笔下 `jq → 晚` 不再影响全拼的 `jq`，反之亦然。
- 键盘选非首位候选不再记录负反馈（避免一次误选把被跳过的词从候选里打没），与 prime5 Stage 2b 一致；语音纠错与显式降权仍保留其负反馈路径。

### 哲学 6 · 规则要有"退休日期"

- 整串恰为五笔码时，码表条目由 `WubiPin` **硬置顶**（见 §3.2 第 5 条）。
- `wubi-pinyin` 的 `−1.20` 软惩罚（`WUBI_FALLBACK_PINYIN_PENALTY`）保留，现在只决定置顶块**之后**的五笔拼接与拼音的相对顺序。
- 回滚开关：`config.toml` 里 `wubi_pin_shortcodes = false`（默认 `true`）。CLI `decode --no-wubi-pin` 做 A/B。

### `AGENTS.md` 的硬性门禁

- **拼音零回归：** 任何五笔改动都不能改变拼音结果。验证方式：`dev_suite` / `test_holdout` / `*_10k` / `v27_stress_1000` 的候选 dump，按分数排序后逐行一致。原始顺序存在同分抖动（同一二进制两次运行就会不同），所以比较要忽略同分内部顺序。
- `cargo +nightly fmt`、`cargo clippy -D warnings`、`cargo test` 全绿。
  - 注：本机 nightly（1.96，2026-03）太旧，解析不了工作区 manifest，`cargo +nightly fmt` 会报错。可直接用 `rustfmt +nightly <files>`，或升级 nightly。
- 提交信息里不加 AI 署名（`AGENTS.md` 规定）。

---

## 3. 我们改了什么 / 必须改什么 / 破坏了什么

### 3.1 改动（相对上游 `main`）

| 层 | 改动 | 对上游的影响 |
|---|---|---|
| `crates/phonetics` | 新增 `InputScheme`（`full/xiaohe/ziranma/microsoft/wubi86/wubi-pinyin`），取代 `ShuangpinScheme` 作为用户可见方案 | **类型变更**，波及 decoder/core/CLI/FFI 的所有方案判断 |
| `crates/wubi`（新） | 键 ↔ id 映射、码校验、探测长度；GB2312 常用字位图（`tools/gen_wubi_common_hanzi.py` 生成） | 新 crate，无依赖回流 |
| `crates/lexicon` | `insert_code_word`、`parse_wubi_rime_yaml`；`.imedict` 区间索引从 420 扩到 1049 槽 | 每个词典多约 8 KB 索引；格式兼容 |
| `crates/decoder` | `MatchKind::Shape`；`populate_wubi_edges`；拼音轨在纯五笔下整段跳过；`wubi-pinyin` 的 −1.20 软惩罚；`WubiPin` 硬置顶；`DecodeContext::wubi_pin` | 所有拼音分支改用显式判断（`uses_full_pinyin()` / `shuangpin()`）；`DecodeContext` 多一个字段 |
| `crates/core` | 配置方案类型、Route A 门控、原样预编辑、挂载包内码表；`wubi_pin_shortcodes` 配置项与 `seal_wubi_pin` | 见 §3.3 配置兼容 |
| `apps/cli` | `--scheme wubi86/wubi-pinyin`、`--wubi-dict`、`--wubi-table`、Rime 五笔表识别 | — |
| macOS 设置 | 两个新选项 | 文案 "拼音方案" → "输入方案" |
| 构建 | MLX Metal 改为可选 feature（CPU-only 可编译）；所有打包路径内置码表与许可证 | 默认 feature 仍含 `metal`；上游 `main` 不带码表 |
| 数据 | `data/wubi86/`（LGPL-3.0，上游 pristine 码表） | 可发布；随包附带许可证与对应源码，见 §0 |

### 3.2 必须遵守的不变式

1. **拼音判断一律显式。** 用 `InputScheme::pinyin()` / `uses_full_pinyin()` / `shuangpin()`。不要把 `pinyin_or_full()` 的结果拿去和 `Full` 比较，那会把纯五笔误当成全拼。`pinyin_or_full()` 只用于已经排除五笔后、需要填一个 `ShuangpinScheme` 值的接口（如 Route A 请求）。
2. **五笔码不进拼音索引**（`skeleton_map`），拼音也不进五笔 id 区间。
3. **Route A 永不处理五笔。**
4. **所有打包路径都带码表，且必须同时带上 `NOTICE` 与 `Contents/Resources/Licenses/`**（MIT/Apache/LGPL、AUTHORS、`NOTICE-Wubi86.md`、`wubi86.dict.yaml` 对应源码）。
5. **Wubi Pin Invariant。** 缓冲区是 1–4 键 `a..=y`、且是码表中的码时，任何对用户可见或可提交的候选列表都满足 `list[0..|P|] == P`。
   - P 是该码的码表条目，按码表顺序（导入 `log_prob` 降序，同分按文件顺序），与习惯、模型无关。`wubi-pinyin` 只保留全部由 GB2312 一、二级字（6,763 字，`chime_wubi::is_common_hanzi`）组成的条目；`wubi86` 不过滤。P 为空时不置顶。
   - 施加点：`LatticeDecoder::finalize_candidates` 返回前（覆盖解码器内重排、单音节过滤、截断，并把被过滤掉的词组注入回来），以及 `InputSession::seal_wubi_pin`。后者在引擎里每次改写 `all_candidates` 之后调用：`recompute_session`、`poll_async_rerank`（Stage-2 与 Route-A 两条）、`rescore_session_with_external_reranker`、Route-A flush。
   - **新增改写 `all_candidates` 的代码，必须在结果可见前调用 `seal_wubi_pin()`。**
   - P 内候选保留原分，不抬分；`score` 在置顶块交界处不单调，测试按位置断言。
   - 选过部分候选（`partial_prefix` 非空）后，剩余缓冲区若恰为一个码，照样置顶。解码器看不到 `partial_prefix`，且剩余键本身就是新码（`khlgwwww` 选 中国 后，`wwww` → 人）。

### 3.3 破坏 / 不兼容之处

| 项 | 说明 | 应对 |
|---|---|---|
| **自动更新** | 上游官方版不含五笔。若自动更新指向上游 release，更新后 `config.toml` 里的 `scheme = "wubi86"` 无法解析，**整份配置被忽略，所有设置在运行时回到默认值**（文件本身还在） | 发布本分支时使用独立 release/tag 与 manifest；或提示用户在 设置 → 版本与自动更新 关掉 **自动检查更新**；回退时先把 `scheme` 改回 `full` |
| 与上游同步 | `InputScheme` 改动面很大，上游每次动方案相关代码都可能冲突 | 按 `docs/how-to-rebase.md` 变基；变基后重跑 §2 的拼音零回归 |
| iOS | `ChimePinyinScheme` 没有五笔项；共享 Rust 核心的方案类型已经变了 | 不在本分支处理 |
| 灰键掩码 | 五笔两种模式下，只要缓冲区全是小写字母就不灰任何键（纯五笔可以连打多词，如 `khlgwwww` → 中国人） | 只有 iOS 读这个掩码；iOS 尚无五笔 |
| 个人词频 | 已按 `HabitFamily` 隔离（§2 哲学 5）；`user_store.db` 自动加列迁移 | 已修 |
| 官方指标 / 论文 / 官网 | 不覆盖五笔 | 不改；五笔指标只在本地 |

---

## 4. 架构速览

```
按键 ─▶ ChimeEngine::recompute_session
          └─▶ LatticeDecoder::build_edges_from
                ├─ 五笔轨  populate_wubi_edges      (scheme.is_wubi())
                │    probe_lengths → encode_code → lookup_exact → Shape 边
                ├─ 拼音轨  build_syllable_spans + populate_mandarin_edges  (scheme.pinyin().is_some())
                ├─ 英文/混输轨（双拼规则更严；全拼与五笔共用）
                └─ wubi-pinyin 且整串为五笔码 → 非 Shape 边 −1.20
          └─▶ 束搜索 → finalize_candidates → (Stage-2 重排) → 候选栏
```

- **打分：** `log_prob`（码表权重按码桶归一，最高 −2.30，衰减下限 −5.90）+ 习惯（`scoped_habit_bonus`，按方案族分开读）+ 码长特异性 `0.04·(len−1)` + 词组凝聚 `0.55·(字数−1)`。
- **长串判别：** `wubi-pinyin` 下，长于 4 键且是规范拼音的串（`nihao`、`jintiantianqi`）不生成五笔边，避免 `niha` 之类的码混进来。

---

## 5. 使用与验证

```bash
make build-wubi-dict                  # data/wubi86 → dist/wubi86.imedict
make install-wubi-dict                # 拷到 ~/Library/Application Support/Chime/dicts/
make local-pkg                        # 本地未签名 .pkg（含码表 + NOTICE + Licenses/）
make macos-bundle                     # 完整 .app（含码表 + NOTICE + Licenses/）
make release-artifacts                # 发布产物（.pkg/.zip，同样含码表 + 许可证）
make wubi-bench                       # benchmarks/wubi_smoke.tsv，应为 42/42
make wubi-pin-bench                   # benchmarks/wubi_pin.tsv，置顶块逐位匹配，应为 100%

target/release/chime decode -s wubi-pinyin \
  --dict dist/core.imedict --wubi-dict dist/wubi86.imedict jq
```

设置：菜单栏 → 偏好设置 → 常规与按键 → 输入方案 → **五笔 86** 或 **五笔 86 + 拼音回退**。

### 5.1 码表保持上游 pristine（撤销极点/QQ 合并）

2026-12-17 许可证整理：`data/wubi86/wubi86.dict.yaml` 恢复为 `rime/rime-wubi` 原始表（136,820 行）；此前的极点五笔 / QQ五笔补充条目因来源未声明许可证而移除，`tools/merge_wubi_tables.py` 已删除，`benchmarks/wubi_pin.tsv` 已按原始码表重新生成（`python3 tools/wubi_pin_bench.py gen`）。

影响示例：`ptkk` 首选回到 `客串`（不再是 `字符串`）；`a` 只置顶 `工`（不再带 `戈`）。

**发布纪律：不要从许可证不明的码表合并条目。** 如需新增数据，先确认许可证兼容 LGPL-3.0 并在 `NOTICE` / `data/wubi86/NOTICE.md` 记录来源。

---

## 6. 已知限制与下一步

1. ~~有左文时简码会被模型挤下去~~、~~单音节过滤删掉四键词组~~：已由 `WubiPin` 修复（2026-12-05）。
2. **置顶的代价：** 音节码上的拼音首选固定退到第 |P|+1 位，例如 `wo` → 伙 > 我、`shi` → 椒 > 是、`deng` → 有情 > 等。"音节码软置顶"配置项尚未实现。
3. 无 `z` 通配 / 反查。
4. `wubi-pinyin` 没有逐段混输：整串要么按五笔，要么按拼音回退。
5. 码表缺失时静默降级，没有提示。

---

## 7. 相关文档

| 文档 | 内容 |
|---|---|
| `docs/wubi.md` | 本说明 |
| `docs/how-to-rebase.md` | 与上游 `main` 同步的变基流程 |
| `data/wubi86/NOTICE.md` | 码表来源与 LGPL 说明 |
| `NOTICE`、`LICENSE-MIT`、`LICENSE-APACHE` | 根目录许可证与第三方署名 |
