# CLI の使い方

リポジトリのルートで `cargo build --release --locked` を実行します。以下はビルドした `target/release/agricola` を使う例です。Windows では実行ファイルに `.exe` が付きます。利用できる引数は `agricola --help` と各サブコマンドの `--help` で確認できます。

## 対局を作る

```sh
agricola=target/release/agricola
save=.local-games/demo.json

"$agricola" --save "$save" new --seed 42 --starting-player 0 --decks e,i,k
"$agricola" --save "$save" --viewer 0 show
"$agricola" --save "$save" --viewer 0 actions
"$agricola" --save "$save" --viewer 0 place --player 0 --worker 0 --space forest --id move-1
"$agricola" --save "$save" --viewer 0 advance --id step-1
```

プレイヤー ID は0〜4です。人物の番号はプレイヤーごとに0から始まります。`--save` で作成・再開するファイルを選び、`--viewer` で観測するプレイヤーを指定します。E、I、K は既定のデッキです。同じ seed とデッキ集合から同じ配札を再現できます。

`actions` の結果に従って操作を選びます。`pending.next_stage` は次に進む処理段階、`decision_player` は判断を行うプレイヤーを示します。判断を要しない処理は `advance` で進めます。失敗した単発コマンドはエラーと非ゼロの終了コードを返します。

## カードを調べる

```sh
"$agricola" catalog
"$agricola" catalog --all
```

`catalog` は実行定義のある1032件を返します。`--all` はカード識別情報1,033件を返します。どちらも保存ファイルを使わず、表示名は持ちません。特定の対局で使えるカードや費用は `actions` で確認します。

## 再開、再送、取消

次回のコマンドに同じ保存ファイルを渡すと、前回に成功した操作の位置から再開します。応答を受け取れなかった場合は、同じ操作 ID と同じコマンドで再送できます。別の操作には新しい ID を割り当てます。取消が利用できるときは `undo` を使います。

```sh
"$agricola" --save "$save" undo --player 0 --id undo-1
```

現在の保存形式は `agricola-cli-v239` です。旧形式の自動移行はありません。保存には対局全体を復元できる情報が含まれるため、プレイヤーへ状態を渡す用途には `show` または `observe` を使います。

ルールリビジョン `card-batch-272-v4` は[カードの組み合わせに関する裁定](card-interaction-rulings.md)を適用します。v3 のセーブや棋譜も読み込めます。再生中に裁定が変わった選択や得点に達すると、該当するカードを示して復元を止めます。その対局を再開するには、保存時のバージョンを使ってください。管理用スナップショットでは、進行中の選択が旧状態と一致せず、整合性エラーと表示される場合もあります。

## JSON Lines で接続する

```sh
"$agricola" --save "$save" serve
```

標準入力へ1行に1つの JSON を送り、標準出力から対応する応答を1行読みます。

```jsonl
{"id":"view-1","method":"observe","player":0}
{"id":"choices-1","method":"actions","player":0}
{"id":"progress-1","method":"apply","viewer":0,"command":{"type":"advance"}}
```

応答には `id`、`ok`、および `result` と `error` のどちらかが入ります。`apply` の `id` は操作 ID を兼ねます。要求の上限は1 MiBです。`serve` が稼働している間は保存ファイルを排他利用するため、操作も観測も同じセッションへ送ります。Bot のセッションには `--bot` を指定します。

## 棋譜を取得・再生する

```sh
"$agricola" --save "$save" record
"$agricola" --save "$save" replay
"$agricola" replay --record record.json
```

`record` は応答の `result` に `GameRecord` を返します。ファイルから再生する場合は、その `result` オブジェクトだけを `record.json` に保存します。棋譜は初期設定と最終分岐に残った判断を保持し、再生結果は棋譜と観測を含みます。棋譜の seed から未公開の内容を推測できるため、進行中の対局では閲覧者に許可された観測を共有してください。
