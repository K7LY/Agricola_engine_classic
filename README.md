# Classic Rules Engine

旧版 Agricola の5人通常ゲームを対象にした、非公式の Rust ルールエンジンです。14ラウンドの進行、農場操作、家族成長、収穫・食料供給、得点、保存・再開、棋譜再生に対応します。カードの実行カタログは1032件で、職業523件、小進歩499件、大進歩10件を含みます。

- `agricola-core` はゲーム状態、合法手、ルール処理、棋譜を扱います。
- `agricola-cli` はコマンドラインと JSON Lines の入出力、ローカル保存を提供します。

カードは ID で識別します。カタログで種別、デッキ、人数条件などを参照できます。ID `110074` は配札の対象に含まれますが、効果の実行は未対応です。配布物はエンジン、CLI、テスト、API 資料で構成されます。Agricola は対応するゲームを識別するための表記です。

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
- [カードの組み合わせに関する裁定](docs/card-interaction-rulings.md)

## ライセンス

このリポジトリのオリジナルのソースコードには [Mozilla Public License 2.0（MPL-2.0）](LICENSE) が適用されます。依存ライブラリはそれぞれのライセンスに従います。元のゲーム名や商標の使用権は、このソフトウェアライセンスの範囲外です。

> This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
