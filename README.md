# eguitest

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

## 記録するもの

- **ウィジェット**：種類、名前、値、オン/オフ、開閉、選択、無効、フォーカス
- **OS への要求**：カーソルの形、コピー、URL を開く、ウィンドウの操作
- **アプリの状態**：`observe` で書いたもの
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
| その他 | `wait(frames)`、`events(vec![..])`（1 フレームに複数の入力） |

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
