# Unbound Engine Demo — Vampire Survivor

基于 [`unbound-ui/unbound-engine`](https://github.com/unbound-ui/unbound-engine) 打造的 3D 吸血鬼幸存者风格演示游戏（独立仓库），内置实时多声部程序化音效输出（`cpal`）、自动增量更新资产与实况视觉采集流水线。

## 安装与游玩

- 推荐通过 [`Unbound Engine Hub`](https://github.com/unbound-ui/unbound-engine-hub/releases) 一键在线下载、校验与增量热更新。
- 也可直接从本仓库 [Releases](https://github.com/unbound-ui/unbound-engine-demo-vampire-survivor/releases) 下载 `survivor-demo-portable-windows-x64.zip` 解压游玩。

## 本地开发

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --bin survivor-demo
```
