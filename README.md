# Classic Rules Engine

旧版 Agricola の5人通常ゲームを対象にした、非公式の Rust ルールエンジンです。14ラウンドの進行、農場操作、家族成長、収穫・食料供給、得点、保存・再開、棋譜再生に対応します。カードの実行カタログは600件で、職業313件、小進歩277件、大進歩10件を含みます。

- `agricola-core` はゲーム状態、合法手、ルール処理、棋譜を扱います。
- `agricola-cli` はコマンドラインと JSON Lines の入出力、ローカル保存を提供します。

カードは ID で識別します。カタログで種別、デッキ、人数条件などを参照できます。未実装のカードは配札されることがありますが、プレイの要求は拒否されます。配布物はエンジン、CLI、テスト、API 資料で構成されます。Agricola は対応するゲームを識別するための表記です。

## ビルド

Rustup と、`rust-toolchain.toml` で指定したツールチェーンを使います。

```sh
cargo build --release --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## ドキュメント

- [CLI の使い方](docs/19-cli-usage.md)
- [エンジンの設計と状態の境界](docs/18-rust-cli-engine.md)

## ライセンス

このプロジェクトのコードには現在、再利用・改変・再配布を許諾するソフトウェアライセンスを付与していません。Cargo で取得する依存ライブラリには、それぞれのライセンスが適用されます。
