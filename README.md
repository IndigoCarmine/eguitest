# eguitest

> [!WARNING]
> **試験的な実装です。ほかのプロジェクトで使うことは、あまりお勧めしません。**
> API や記録ファイルの形式は、予告なく変わります。動作の保証やサポートはなく、確認したのは Linux だけです。
>
> **This is an experiment, and not recommended for use in your projects.**
> The API and the format of the traces may change without notice. There is no support, and it has
> been tried on Linux only.

egui の UI の**動作**が変わっていないかを自動テストするライブラリです。

入力の台本を 60 fps で 1 フレームずつ再生し、各フレームの UI の状態をテキストファイルに記録します。
次からのテストでは、記録と違う動きをしたら失敗します。最後の状態だけでなく途中も比べるので、
「同じ倍率に着くが、ズームの速さが変わった」といった違いも見つかります。

[egui_kittest](https://crates.io/crates/egui_kittest) の上に作ってあります。画面もGPUも要りません。

| 対象 | バージョン |
| --- | --- |
| egui / egui_kittest | 0.37 |
| Rust | 1.95 以上 |

## 使い方

```toml
[dev-dependencies]
eguitest = { git = "https://github.com/IndigoCarmine/eguitest" }
```

`tests/ui.rs` に書きます。

```rust,no_run
use eguitest::{Script, Suite, harness, scripts};

#[derive(Default)]
struct App { count: i32, zoom: f32 }

fn ui(ui: &mut egui::Ui, app: &mut App) {
    if ui.button("+1").clicked() {
        app.count += 1;
    }
    ui.label(format!("Count: {}", app.count));
}

#[test]
fn the_ui_behaves_as_recorded() {
    let start = || harness().with_size([400.0, 300.0]).build_ui_state(ui, App::default());

    let mut suite = Suite::new(env!("CARGO_MANIFEST_DIR"), "tests/traces/ui.txt")
        // ウィジェットに現れない状態（キャンバスの表示位置など）も記録する。省略可
        .observe(|app: &App, seen| seen.num("zoom", [app.zoom]));

    // 自分で書いた台本
    suite.play("count to two", start(), Script::new().click("+1").wait(20).click("+1"));
    // 最初の画面にある、クリックできるもの全部を 1 つずつクリックする
    suite.play_all(scripts::every_click(&start()), start);

    suite.check();
}
```

1. **初回**は記録ファイルを作って失敗します。中身が正しい動作か確かめて、コミットしてください。
2. **2 回目から**は記録と比べます。
3. **意図して動作を変えたとき**は `EGUITEST_UPDATE=1 cargo test` で更新し、`git diff` で変わった所を確かめます。

失敗すると、最初に食い違ったフレームと、そのときの入力が出ます。

```text
## count to two
first differs in frame 4 (release Primary): - recorded, + now
  - Label "Count: 1"
  + Label "Count: 2"
it ends differently too
```

`eframe::App` をまるごとテストするときは、`features = ["eframe"]` を付けて
`harness().build_eframe(|cc| App::new(cc))` を使います。

台本が多くて遅いときは、アプリの `Cargo.toml` で依存クレートだけ最適化すると速くなります。

```toml
[profile.dev.package."*"]
opt-level = 2
```

## 長い手順を部品にする

`Script` はただの値なので、変数に入れたり、関数で作ったりできます。毎回違う所は関数の引数にします。

```rust,ignore
fn write_memo(text: &str) -> Script {
    Script::new()
        .part("begin", Script::new().click(At::id("new")))    // 差し替えられる部品
        .expect(At::id("save"))
        .type_text(text)
        .part("save", Script::new().click(At::id("save")))
        .expect_call("save")
}

// つなぐ
let two = write_memo("tea").then(write_memo("rice"));

// 一部だけ差し替える
let by_key = write_memo("tea").with("save", Script::new().hold(scripts::CTRL).key(Key::S).hold(Modifiers::NONE));

// 部品のやり方を変えて全部試す（台本の名前は "save: mouse" と "save: shortcut"）
suite.play_all(write_memo("tea").variants("save", [("mouse", mouse), ("shortcut", shortcut)]), start);
```

- `with` は、その名前の部品をすべて（部品の中の部品も）差し替えます。その名前の部品がなければ panic します。
- 空の台本を `part` に入れておくと、必要なときだけ手順を差し込む場所になります。
- 記録の `@` の行と失敗の知らせに、`save: release Primary` のように部品の名前が付きます。
  ここは比較しないので、手順を部品に分けただけなら記録の更新は要りません。
- `hold` で押したままの修飾キーは、次の部品にも引き継がれます。離すには `.hold(Modifiers::NONE)` と書きます。

## ボタンの名前が変わっても通るようにする

ウィジェットは、ふつう種類と名前で見分けます。そのため、名前を変えるとテストが失敗します。
アプリ側で ID を付けると、名前ではなく ID で見分けます。ID は画面には出ません。

```toml
[dependencies]        # アプリ本体に入れる。egui のほかには何も要らない小さなクレート
eguitest_id = { git = "https://github.com/IndigoCarmine/eguitest" }
```

```rust,ignore
use eguitest_id::TestId as _;

if ui.button("Save file").test_id("save").clicked() { .. }   // アプリ
Script::new().click(At::id("save")).expect(At::id("new"));   // 台本
```

- 名前を変えても台本はそのまま動き、記録との違いは名前の 1 行だけになります。

  ```text
  - Button id "save" name = "Save"
  + Button id "save" name = "Save file"
  ```

- この違いは、ふつうは失敗です。`EGUITEST_IGNORE_NAMES=1` か `.ignore_names(true)` で失敗にしなくなります。
  CI だけで設定すれば、CI は通し、手元では気づけます。`EGUITEST_UPDATE=1` の更新では、新しい名前も記録します。
- `ui.label(..)` に付けると、その文字は名前ではなく値として扱い、いつも比べます（`Label id "count" = "Count: 1"`）。
- ウィンドウは `show` が返す `response` に付けます。中のウィジェットも、題名の変更に影響されなくなります。
- 同じ画面で同じ ID を使わないでください。一覧の行には `format!("open-{n}")` のように付けます。
- ID のないウィジェットの名前は、無視できません。
- 名前で大きさや位置が変わるので、`.layout(true)` と `.record_effort(true)` では失敗することがあります。

## 画面遷移と関数の呼び出しを確かめる

台本の途中に、こうなるはずという期待を書けます。記録との比較とは別に、その場で確かめます。

```rust,ignore
let mut suite = Suite::new(env!("CARGO_MANIFEST_DIR"), "tests/traces/screens.txt")
    .calls("my_app")   // このクレートの関数の呼び出しを記録する
    .repaints(true);   // 再描画を要求したコードの場所も書く

let edit = Script::new()
    .click("Buy milk")
    .expect("Save").expect_gone("New")          // 編集画面に移った
    .expect_call("open(memo=0)")
    .type_text(" and eggs")
    .expect_no_call("save")                     // まだ保存していない
    .click("Save")
    .expect_call("save")
    .expect("New");                             // 一覧に戻った
let after = suite.play("edit a memo", start(), edit);
assert_eq!(after.state().memos[0], "Buy milk and eggs");
```

- 期待したものがすぐ現れないときは、最大 60 フレーム待ちます（`settle` で変更）。
- `expect_call` を続けて書くと、呼ばれる順番も確かめます。
- ハーネスは `play` から返るので、続きの操作を別の台本として再生できます。

呼び出しを記録したい関数には印を付けます。Rust では、印のない関数の呼び出しは外から分かりません。

```rust,ignore
#[tracing::instrument(skip(self))]   // skip した引数は記録しない
fn open(&mut self, memo: usize) { .. }
```

記録にはこう残ります。`[repaint: ..]` は、そのフレームを描かせた `request_repaint` の場所です。
行番号は編集のたびに変わるので、比較はしません。

```text
@18 release Primary
+ call 1 = save(memo=0, text="Buy milk and eggs")
~ screen = List
@19 wait for "New" to be there [repaint: examples/memo/src/lib.rs:52]
- Button "Save"
+ Button "New"
```

egui は毎フレーム UI 全体のコードを動かすので、「画面の一部だけを更新したコード」というものはありません。
変わった部分は `+` `-` `~` の行、描き直しを求めた場所は `[repaint: ..]` で見ます。

## 操作の手間を計算する

どの台本も、再生すると手間が計算されます。

```rust,ignore
println!("{}", suite.effort_table(&Pace::default()));
let effort = suite.effort("new memo by mouse");
assert!(effort.clicks <= 2);
assert!(effort.smallest().unwrap() >= 20.0);    // 小さすぎるボタンがない
```

| script | travel | clicks | drags | smallest target | bits | keys | chords | at once | switches | seconds |
| --- | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: |
| new memo by mouse | 215 | 2 | 0 | 20.0 | 4.51 | 3 | 0 | 1 | 2 | 3.09 |
| new memo by keyboard | 0 | 0 | 0 | - | 0.00 | 7 | 2 | 2 | 0 | 1.96 |

**数えるだけで決まる値**

| 項目 | 意味 |
| --- | --- |
| `travel`、`dragged` | ポインタが動いた道のり（ポイント）。最初は画面の中央から |
| `clicks`、`drags` | 回数。ダブルクリックは 2 |
| `smallest` | いちばん小さい的の、短い方の辺。見えている当たり判定の大きさ |
| `keys` | 押したキーの数。修飾キーも 1 つと数える |
| `chords`、`keys_at_once` | 同時押しの回数と、同時に押す最大の数（Ctrl+Shift+S は 3） |
| `switches` | マウスとキーボードの間で手を移した回数 |
| `notches`、`swiped`、`pinches` | ホイール、スワイプ、ピンチの量 |

**モデルによる値**（方法どうしを比べるための目安で、人を測った値ではありません）

- `bits`：狙う難しさ。フィッツの法則で、的ごとに `log2(距離 / 的の幅 + 1)` を足します。
  遠いほど、小さいほど大きくなります。幅には縦と横の短い方を使います（MacKenzie と Buxton の smaller-of）。
- `seconds`：知っている操作をするのにかかる時間。`bits ÷ 速さ` に、キー、ボタン、持ち替えの時間を足します。
  定数は Keystroke-Level Model などの値で、`Pace` で変えられます。

`seconds` に入らないもの：考える時間、探す時間、アプリの待ち時間、スクロールとピンチ。
指の届きにくさ（Ctrl+F12 など）や覚えにくさも評価しません。抜けがある行は `≥` を付けて表示します。

キャンバスに描いた図形は、egui から見ると大きな 1 つの領域なので、的の大きさを台本に書きます。
書かないとキャンバス全体の大きさで計算し、簡単すぎる値になります。

```rust,ignore
Script::new().click(At::from(pos2(200.0, 250.0)).within([12.0, 12.0]))
```

ドラッグの終点も同じです。`within` もウィジェット名もなければ、難しさは不明（`unknown_aims`）とします。

`.record_effort(true)` にすると手間も記録され、ボタンが小さくなったり遠くなったりしたときにテストが失敗します。

## サンプル

[`examples/memo`](examples/memo) は、一覧、編集、削除の確認の 3 画面を持つメモアプリです。
テストは [`tests/ui.rs`](examples/memo/tests/ui.rs)、記録は [`tests/traces`](examples/memo/tests/traces) にあります。

```sh
cargo run -p memo                                  # アプリを起動
cargo test -p memo                                 # テスト
cargo test -p memo effort -- --nocapture           # 手間の表を表示
```

## 記録するもの

- **ウィジェット**：種類、名前、値、オン/オフ、開閉、選択、無効、フォーカス
- **OS への要求**：カーソルの形、コピー、URL を開く、ウィンドウの操作
- **アプリの状態**：`observe` で書いたもの
- **関数の呼び出し**：`calls` を指定したときだけ
- **操作の手間**：`.record_effort(true)` にしたときだけ
- **位置と大きさ**：`.layout(true)` にしたときだけ

数値は 0.002 までの差を許します（`tolerance` で変更）。OS による計算の丸めの違いのためです。
ウィジェットの文字列に入っている数字は、そのまま比べます。

## 台本

| 操作 | メソッド |
| --- | --- |
| クリック | `click("名前")`、`click(pos2(x, y))`、`click_button(button)` |
| ポインタの移動 | `move_to`、`move_by` |
| ドラッグ | `drag_to(from, to, frames)`、`drag(button, &steps)`、`press` / `release` |
| キー | `key`、`hold(modifiers)`、`type_text` |
| スクロール、ピンチ | `wheel`、`swipe`、`zoom` |
| 組み立て | `then`、`part`、`with`、`variants` |
| 期待 | `expect`、`expect_gone`、`expect_call`、`expect_no_call` |
| その他 | `wait(frames)`、`events(vec![..])`（1 フレームに複数の入力） |

場所には `At::id("save")` も使えます。
同じ名前のウィジェットが複数あるときは `At::role(Role::Button, "名前")` か位置で指定します。

出来合いの台本もあります。
`scripts::mouse(at)`（ホイールと各ボタン）、`scripts::trackpad(at)`（スワイプとピンチ）、
`scripts::keys(..)`（キーと修飾キーの総当たり）、`scripts::every_click(&harness)`。

## 見つけられないもの

- **色、フォント、描画の崩れ**：画像の比較が要ります。egui_kittest の `snapshot` を使ってください。
- **ウィジェットの並び順**：`.layout(true)` なら位置の違いとして見つかります。
- **アニメーションの途中**：egui_kittest がアニメーションを切るためです。ホイールの滑らかさは記録されます。
- **別スレッドや時刻に左右される動作**：毎回違う結果になるので、テスト用に固定してください。
- **スクロールで隠れたウィジェット**：`every_click` は、その位置に見えている別のものをクリックします。

## ライセンス

Copyright © 2026 IndigoCarmine.

[MIT](LICENSE-MIT) と [Apache-2.0](LICENSE-APACHE) のどちらかを選んで使えます（MIT OR Apache-2.0）。
