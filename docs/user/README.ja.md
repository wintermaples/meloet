# meloet をつかう人へ

meloet は、MIDI 鍵盤を買ったばかりの人のための DAW です。この書類は、meloet を入れて、つかって、消すまでの案内です（作る人向けの書類は `docs/development/` にあります）。

いまの版は 0.10.1 です。パブリックアルファです。Windows 11（x64）と、Ubuntu 24.04 ・ 26.04（amd64）で動きます。画面は 1280 × 720 以上の大きさが要ります（拡大率 125 % のときは 1600 × 900 以上）。

## 入れかた

### Windows

1. GitHub の Release のページから、`meloet_0.10.1_x64-setup.exe` を取ります。
2. 取ったファイルをひらきます。インストーラーには、まだ署名がありません。そのため Windows が「Windows によって PC が保護されました」と出すことがあります。そのときは「詳細情報」を押してから「実行」を押します。
3. インストーラーの言うとおりに進めます。meloet はいまのユーザーのためだけに入り、管理者の権限は要りません。デスクトップにショートカットを作るかは、最後のページでえらべます。
4. スタートメニューに「meloet」が出ます。`.meloet` のファイルをひらくと、meloet でひらきます。

入る物（Windows）:

| 場所 | 中身 |
|---|---|
| `%LOCALAPPDATA%\Programs\meloet\meloet.exe` | meloet 本体 |
| `%LOCALAPPDATA%\Programs\meloet\meloet-plughost.exe` | プラグインを動かす係（meloet が自分で起こします） |
| `%LOCALAPPDATA%\Programs\meloet\meloet-mcp.exe` | AI のアプリと meloet をつなぐ橋（「AI とつなぐ」を見てください） |
| `%LOCALAPPDATA%\Programs\meloet\LICENSE.txt`、`NOTICE.txt` | ライセンス（MPL-2.0）と、使っている部品の帰属表示 |

Windows では、まだ次のことができません。

- 外の機械（シンセサイザーなど）へ MIDI を送ること。棚の「外の機械」で鳴らすことと、「MIDI クロックを送る」は、いまは Ubuntu だけです。
- LV2 のプラグイン。Windows で読めるのは VST3 です。

### Ubuntu

1. GitHub の Release のページから、`meloet_0.10.1_amd64.deb` を取ります。
2. 端末をひらき、取ったファイルのある場所で、次を打ちます。

   ```bash
   sudo apt install ./meloet_0.10.1_amd64.deb
   ```

   `./` を忘れないでください。meloet が使う部品（WebKitGTK、ALSA、PipeWire など）も、いっしょに入ります。

3. アプリの一覧に「meloet」が出ます。端末から `meloet` と打っても起動します。

入る物（Ubuntu）:

| 場所 | 中身 |
|---|---|
| `/usr/bin/meloet` | meloet 本体 |
| `/usr/bin/meloet-plughost` | プラグインを動かす係（meloet が自分で起こします。じかに起動する物ではありません） |
| `/usr/bin/meloet-mcp` | AI のアプリと meloet をつなぐ橋（AI のアプリが起こします。じかに起動する物ではありません。「AI とつなぐ」を見てください） |
| `/usr/lib/meloet/wine/meloet-plughost.exe` | Windows 用のプラグインを Wine の上で動かす係（「Windows のプラグイン」を見てください） |
| `/usr/share/applications/meloet.desktop` | アプリの一覧に出すための物 |
| `/usr/share/doc/meloet/` | ライセンス（`LICENSE`、MPL-2.0）と、使っている部品の帰属表示（`NOTICE`） |

## 鍵盤のつなぎかた

1. MIDI 鍵盤を USB でつなぎます。meloet を起動する前でも、後でもかまいません。
2. 鍵盤がないあいだは、入力計に「鍵盤を USB でつなぐと、ここに出ます。つながなくても、マウスで音を書けます。」と出ます。
3. つなぐと、入力計に鍵盤の名前が出ます。はじめてのときは「音をどこから鳴らしますか」と、音の出口の一覧が出ます。↑ ↓ でえらび、Enter で決まります。行ごとのテスト音で、どこから鳴るか確かめられます。
4. えらんだ出口は覚えていて、次からは聞きません。あとから「音の設定」（Ctrl+,）で変えられます。

## 音の素材の包み

最初から入っている 31 の音色のうち、グランドピアノなど 26 の音色の音は、meloet には入っていません（のこりの 5 つは、計算で作る音です）。はじめて起動したときに、インターネットから取りにいきます（約 240 MB）。

- 起動すると「音の素材（約 240 MB）を取りにいきます」と出ます。「取りにいく」を押すと取りはじめます。「あとで」を押すと、次の起動でまた聞きます。
- 取っている間も、鍵盤で弾けます。まだ取れていない音色は、サイン波で代わりに鳴ります。取れた音色から、本当の音で鳴りはじめます（グランドピアノがいちばん先です）。
- とちゅうでインターネットが切れても、取った所までは残ります。次は続きから取ります。
- 置き場所は、Windows では `%LOCALAPPDATA%\meloet\sounds\`、Ubuntu では `~/.local/share/meloet/sounds/` です（`XDG_DATA_HOME` を決めていれば、その下の `meloet/sounds/`）。
- 新しい包みがあるかは、1 日に 1 回まで見にいきます。見にいくのは目録のファイル 1 つだけで、名前などは送りません。
- meloet がインターネットにつなぐのは、音の素材を取るときと、新しい版が出ているかを見るとき（[新しい版のお知らせ](#新しい版のお知らせ)）だけです。

## プラグイン

meloet は VST3 と LV2 のプラグインを読みます。次の場所を、はじめの起動のあとにスキャンして、棚の「あとから入れたもの」にならべます。

| 形式 | 場所 |
|---|---|
| VST3（Windows） | `%LOCALAPPDATA%\Programs\Common\VST3`、`C:\Program Files\Common Files\VST3` |
| VST3（Ubuntu） | `~/.vst3`、`/usr/lib/vst3`、`/usr/local/lib/vst3` |
| LV2（Ubuntu だけ） | `~/.lv2`、`/usr/lib/lv2`、`/usr/local/lib/lv2`（と `LV2_PATH` の場所） |

ほかの場所にあるときは、「音の設定…」▸「くわしい設定」の「プラグインの場所」で、「場所を足す…」を押して足せます。

プラグインは meloet とは別のプロセス（`meloet-plughost`）で動きます。プラグインが止まっても、meloet と曲は無事です。

### Windows のプラグイン（Wine で動かす）

Ubuntu だけの、試験的な機能です。Windows の meloet は、Windows 用の VST3 をそのまま読むので、これは要りません。

64 ビットの Windows 用の VST3 プラグインも、Wine を通して使えます。

1. Wine 11 以降を自分で入れます（[WineHQ](https://www.winehq.org/) からなど）。meloet は Wine を入れません。`PATH` にある `wine` を使います。
2. プラグインの Windows 用のインストーラーを、meloet 用の Wine の置き場（プレフィックス）で動かします。置き場は `~/.local/share/meloet/wine` です（`XDG_DATA_HOME` を決めていれば、その下の `meloet/wine`）。

   ```bash
   WINEPREFIX=~/.local/share/meloet/wine wine <インストーラー.exe>
   ```

3. meloet を起動しなおします。プラグインが見つかり、棚の「あとから入れたもの」にならびます（meloet を起動したときに、この置き場がもうあったなら、「もう一度スキャン」でも見つかります）。

- 自分の Wine のプレフィックス（`~/.wine` など）にもう入れてあるプラグインを使うときは、`MELOET_WINE_PREFIX=$HOME/.wine meloet` と打って起動します。meloet はそのプレフィックスをそのまま使い、中に何も書きこみません。
- Wine が入っていても、Windows 用のプラグインが見つかるまで、meloet は Wine を動かしません。使わないようにするときは、`MELOET_WINE_HOST=0 meloet` と打って起動します。
- 使えるのは 64 ビットの VST3 だけです。プラグインの窓は、meloet とは別の窓でひらきます。
- プラグインの窓から、ノートを meloet へドラッグできます。マウスのボタンを離した所の鍵盤のトラックに入ります。
- メーカーのアプリが動いている間だけ読みこめるプラグインもあります。たとえば UJAM のプラグイン（Virtual Pianist VOGUE など）は、UJAM App が動いている間だけ読みこめます。

## できること

meloet でできることは、[できることの一覧](features.ja.md)に、画面のまとまりごとに 1 行ずつならべてあります。

キーを忘れたら、メニュー「ヘルプ」▸「キーの一覧」で見られます。上の箱に「ループ」や「Ctrl」と打つと絞りこめます。Esc で閉じます。「ヘルプ」▸「使い方をひらく」で、この案内をブラウザでひらきます。

## 新しい版のお知らせ

新しい版が出ると、止まっているときに状態行でお知らせします（1 日に 1 回まで。送るのは meloet の版だけです）。「くわしい設定」の「新しい版をたしかめる」で切れます。入れるのは手で行います（deb かインストーラーを取って、[入れかた](#入れかた)と同じように入れます）。

## AI とつなぐ

試験的な機能です。AI のアプリ（Claude Code や Claude Desktop など、MCP という約束で話せる物）から、動いている meloet を使えるようにできます。AI にできること:

- 曲を読んで、助言する。
- 頼まれたら、曲に書く（ノート、ミキサー、エフェクト、音色、オートメーション、トラックやクリップ、保存 ・ ひらく ・ 書き出し）。書いた物は 1 手ずつ取り消せます。いくつもの変更を、まとめて 1 手にすることもできます。
- MIDI ファイル（.mid）を曲に読みこむ。曲のノートを MIDI ファイルに書き出す。
- プラグインのプリセットを選ぶ ・ 保存する。プラグインの設定をまるごと読んで、もとに戻す。Surge XT では、パッチの中身（LFO でビブラートをかけるなど、モジュレーションの割り当て）も変えられます。
- ドラムのトラックで、どの鍵盤がどの太鼓かを調べる。
- ミュートの組み合わせに名前をつけて曲に残し、あとで呼び出す。
- この PC にある曲のファイルを探す（最近ひらいた曲、曲のフォルダ）。
- 書き出した音を調べて、音の大きさなどを数で伝える。高い音 ・ 低い音のどのあたりが鳴っているか、2 つのトラックが同じ高さでぶつかっていないかも調べます。音色を知るために、1 つの音だけを書き出すこともできます。

### オンにする

「音の設定…」▸「くわしい設定」の「AI とつなぐ」をオンにします。はじめはオフです。

- オンの間だけ、この PC の中に、AI のアプリがつなぐ口をひらきます。同じユーザーで動いているアプリだけがつなげます。ほかの人や、インターネットからはつなげません。
- 右に、いまの口のようすが出ます。「閉じています」（オフ）、「待っています」（オンで、AI はまだつないでいない）、「つながっています」。
- オフにすると口を閉じ、つながっていた AI も切れます。
- オン ・ オフは meloet が覚えています（曲には入りません）。
- AI のために書き出した音のファイルは、同じユーザーだけが読める一時フォルダ（Ubuntu では `/tmp/meloet-ai-<ユーザーの番号>`、Windows ではユーザーの一時フォルダの中の `meloet-ai-<番号>`）に置かれ、1 時間たつか、「AI とつなぐ」をオフにするか、meloet を終えると消えます。AI（Claude）は音を耳で聞くのではなく、AI のアプリが自分のプログラムでそのファイルを読みます。
- 保存していない変更があるときは、AI は曲をひらいたり新しい曲にしたりしません。
- AI のアプリは、読んだ曲の中身（ノートやテンポなど）を、そのアプリの会社のサーバーに送ることがあります。何が送られ、どう使われるかは、そのアプリの決まりを見てください。

### AI のアプリに登録する

AI のアプリが `/usr/bin/meloet-mcp` を起こし、それが meloet の口につなぎます。AI のアプリを先に起動してもかまいません。meloet で「AI とつなぐ」をオンにすると、次に AI に頼んだときに、ひとりでにつながります。録音中と書き出し中は、AI は曲を変えられません。

Claude Code では、端末で次を 1 回打ちます。

```bash
claude mcp add --transport stdio --scope user meloet -- /usr/bin/meloet-mcp
```

Claude Desktop（Linux 版はベータです）では、設定のファイル `~/.config/Claude/claude_desktop_config.json` に、次のように書きます。ほかの物がもう書いてあるときは、`mcpServers` の中に `meloet` の行を足します。書いたら Claude Desktop を起動しなおします。

```json
{"mcpServers": {"meloet": {"command": "/usr/bin/meloet-mcp"}}}
```

設定のファイルの場所と書きかたは、AI のアプリの版によって変わることがあります。

Windows では、橋は `%LOCALAPPDATA%\Programs\meloet\meloet-mcp.exe` にあります（インストーラーは PATH に足しません）。Claude Code では、コマンドプロンプトで次を 1 回打ちます。ほかの AI のアプリには、この場所を `C:\Users\<ユーザー名>\AppData\Local\Programs\meloet\meloet-mcp.exe` のように書きます。

```bat
claude mcp add --transport stdio --scope user meloet -- "%LOCALAPPDATA%\Programs\meloet\meloet-mcp.exe"
```

### AI が書いた物を戻す

AI が曲に書いた物は、ふつうの操作と同じように、取り消しの履歴に 1 手ずつ出ます。気に入らなければ、「取り消す」（Ctrl+Z）や「取り消しの履歴」の帯（H）で戻せます。AI がまとめて変えた物は 1 手なので、1 回で戻ります。

AI がまとめて変えている間（ふつうは一瞬です）、あなたの操作は少し待ってから行われます。鍵盤の音はいつもどおり鳴ります。

## 困ったとき

### 音が出ない

- 状態行に「出口: まだ」と出ていたら、音の出口をまだえらんでいません。「音の設定」（Ctrl+,）でえらびます。
- えらんだ出口に何もささっていないと、状態行でそう言います。ヘッドホンやスピーカーをさすか、ほかの出口をえらびます。
- Ubuntu では、PipeWire が動いているか確かめます。端末で `systemctl --user status pipewire wireplumber` と打ち、どちらも `active (running)` なら動いています。止まっていたら `sudo apt install pipewire wireplumber` で入れ、ログインしなおします。
- トラックやマスターのミュート、フェーダーの位置も見てください。

### 鍵盤が出ない

- USB のケーブルを、さしなおしてみます。
- Ubuntu では、端末で `aconnect -l` と打ち、鍵盤の名前が出るか見ます（`aconnect` は `alsa-utils` の中にあります）。ここにも出ないときは、PC が鍵盤を見つけていません。ほかの USB の口や、ほかのケーブルを試してください。
- Windows では、鍵盤が見つかっても使えないとき、「音の設定」の鍵盤の欄に、わけが出ます（ほかのアプリが使っているかもしれない、動かせない機器がある、など）。
- 鍵盤によっては、電源のスイッチや、USB MIDI のモードの切りかえがあります。鍵盤の説明書を見てください。

### 音の素材が取れない

- インターネットにつながっていないと出たら、つながってから「もう一度」を押します。取った所までは残っています。
- ディスクがいっぱいと出たら、音の素材の置き場所（Windows では `%LOCALAPPDATA%`、Ubuntu では `~/.local/share`）のあるディスクに、言われた分の空きを作ります。
- こわれていたと出たら、しばらくしてから、もう一度ためしてください。

### 長い場所の名前（Windows）

Windows では、260 文字をこえる場所（フォルダとファイルの名前をつなげた物）は、Windows の「長いパス」の設定がオンのときだけ使えます。meloet はこの設定を変えません。オンにするには、管理者がコマンドプロンプトで次を打ちます。

```bat
reg add HKLM\SYSTEM\CurrentControlSet\Control\FileSystem /v LongPathsEnabled /t REG_DWORD /d 1 /f
```

### ようすを見る（ログ）

meloet は、困ったときのようすを書き出します。困ったことを伝えてくれるときは、その文を写してください。

- Ubuntu では、アプリの一覧からではなく、端末で `meloet` と打って起動すると、そこに出ます。
- Windows では、meloet を閉じてから、コマンドプロンプトで次を打って起動します。デスクトップの `meloet.log` に書かれます。

  ```bat
  "%LOCALAPPDATA%\Programs\meloet\meloet.exe" 2> "%USERPROFILE%\Desktop\meloet.log"
  ```

## 消しかた

### Windows

「設定」▸「アプリ」▸「インストールされているアプリ」で meloet を消します。次の物は残ります。要らなければ、手で消してください。

| 場所 | 中身 |
|---|---|
| `%APPDATA%\meloet` | 設定、自分で残したプリセット、雛形など |
| `%LOCALAPPDATA%\meloet` | 音の素材の包み、足した SF2 と SFZ の写し、なおすためのファイル、作りなおせる物 |

作った曲（はじめは「ミュージック」の中の `meloet`）は、meloet を消しても残ります。

### Ubuntu

```bash
sudo apt remove meloet
```

meloet の本体と `meloet-plughost` が消えます。次の物は、あなたの家のフォルダに残ります。要らなければ、手で消してください。

| 場所 | 中身 |
|---|---|
| `~/.config/meloet/` | 設定（音の出口、拡大率、足したプラグインの場所など）、自分で残したエフェクトのプリセット、プラグインのお気に入り、雛形、型、新しい版を最後に見た日 |
| `~/.local/share/meloet/sounds/` | 音の素材の包み（約 240 MB） |
| `~/.local/share/meloet/sf2/` | 足した SF2 と SFZ の写し |
| `~/.local/share/meloet/wine/` | meloet 用の Wine の置き場と、そこに入れた Windows 用のプラグイン（Windows 用のプラグインを使ったときだけ） |
| `~/.local/state/meloet/` | なおすためのファイル（保存していない変更）、最近ひらいた曲の一覧 |
| `~/.cache/meloet/` | プラグインのスキャンの記録、波形などの、作りなおせる物 |

作った曲（はじめは `~/ミュージック/meloet/` の下）は、あなたのファイルなので、meloet を消しても残ります。

```bash
rm -rf ~/.config/meloet ~/.local/share/meloet ~/.local/state/meloet ~/.cache/meloet
```

（`XDG_CONFIG_HOME` などを決めている人は、その下の `meloet/` です。）
