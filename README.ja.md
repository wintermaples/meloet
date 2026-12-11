<p align="center"><img src="crates/meloet-app/icons/128x128.png" width="128" alt="meloet のロゴ"></p>

<h1 align="center">meloet</h1>

<p align="center">MIDI 鍵盤を買ったばかりの人のための DAW です。</p>

<p align="center">
  <a href="https://github.com/wintermaples/meloet/actions/workflows/ci.yml"><img src="https://github.com/wintermaples/meloet/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="#ライセンス"><img src="https://img.shields.io/badge/license-MPL--2.0-blue" alt="ライセンス: MPL-2.0"></a>
</p>

<p align="center"><a href="README.md">English</a> | 日本語</p>

<p align="center"><img src="docs/images/readme-app.png" width="800" alt="meloet の画面: 曲のアレンジとピアノロール"></p>

> [!NOTE]
> meloet はいま、パブリックアルファです。Windows 11（x64）と Ubuntu 24.04 ・ 26.04（amd64）で動きます。まだ変わる所があり、不具合も残っています。大事な曲は、写しを残しておいてください。

## インストール

### サポート環境

- Windows 11（x64）、または Ubuntu 24.04 か 26.04（amd64）。Ubuntu では、音は PipeWire を通して出します。
- 1280 × 720 以上の大きさの画面（拡大率 125 % のときは 1600 × 900 以上）。
- USB の MIDI 鍵盤。鍵盤がなくても、パソコンの文字のキーで弾いたり、マウスでノートを書いたりできます。
- はじめの 1 回は音の素材の包み（約 240 MB）を取るために、インターネットにつながっている必要があります。

### Windows: インストーラーを入れる

1. [Releases のページ](https://github.com/wintermaples/meloet/releases)から `meloet_0.10.1_x64-setup.exe` を取ります。
2. 取ったファイルをひらきます。インストーラーには、まだ署名がありません。そのため Windows が「Windows によって PC が保護されました」と出すことがあります。そのときは「詳細情報」を押してから「実行」を押します。ブラウザが、ファイルを残す前にたずねることもあります。
3. インストーラーの言うとおりに進めます。meloet はいまのユーザーのためだけに入ります（`%LOCALAPPDATA%\Programs\meloet`）。管理者の権限は要りません。
4. スタートメニューの「meloet」から起動します。はじめて起動すると、音の素材の包みを取るかを聞かれます（Ubuntu と同じです）。

消すときは、「設定」▸「アプリ」▸「インストールされているアプリ」で meloet を消します。作った曲、設定（`%APPDATA%\meloet`）、音の素材の包み（`%LOCALAPPDATA%\meloet`）は残ります。

### Windows でまだできないこと

- 外の機械（シンセサイザーなど）へ MIDI を送ること。棚の「外の機械」で鳴らすことと、「MIDI クロックを送る」は、いまは Ubuntu だけです。
- LV2 のプラグイン。Windows で読めるのは VST3 です。
- 下の「Windows のプラグイン（Wine で動かす）」は、Ubuntu で Windows 用のプラグインを使うための物です。Windows では、VST3 のプラグインをそのまま読みます。

### Ubuntu: deb を入れる

1. [Releases のページ](https://github.com/wintermaples/meloet/releases)から `meloet_0.10.1_amd64.deb` を取ります。まだ deb が置かれていないときは、自分で作れます（[deb を作る](docs/development/ubuntu.md#build-the-deb)、英語）。
2. 端末をひらき、取ったファイルのある場所で、次を打ちます。

   ```bash
   sudo apt install ./meloet_0.10.1_amd64.deb
   ```

   `./` を忘れないでください。meloet が使う部品（WebKitGTK、ALSA、PipeWire など）も、いっしょに入ります。

3. アプリの一覧の「meloet」から起動します。端末で `meloet` と打っても起動します。
4. はじめて起動すると、音の素材の包みを取るかを聞かれます。「取りにいく」を押すと取りはじめます。取っている間も鍵盤で弾けて、まだ届いていない音色はサイン波で代わりに鳴ります。

消すときは `sudo apt remove meloet` と打ちます。設定と音の素材の包みは家のフォルダに残ります。残る場所と消しかたは[利用者向けの案内](docs/user/README.ja.md#消しかた)の「消しかた」にあります。

## 主な機能

- **録音**：USB の MIDI 鍵盤から、カウントインのあとに録れます。ループでテイクを作る、同じテイクに足していく（「重ねる」）、弾き直した所だけを入れかえる（「弾き直し」）、決めた範囲の中だけ録る（「パンチ」）ことができます。録音を押さずに弾いたものも残せます（Shift R）。パソコンの文字のキーで弾く（Ctrl K）、和音をアルペジオにする、1 音ずつ書く、何本かの鍵盤のトラックにいっしょに録ることもできます。
- **ピアノロール**：ノートを書く、動かす、クオンタイズする（ノリの型や、弾く人のタイミングのクセを残すこともできます）。ベロシティと CC の帯、スケール固定（9 種類）、調の和音、よくあるコード進行 21 個、和音の形、ドラムの型 49 個、ノートの加工（ストラム、移調など）、テイクのくらべ、ゆっくり聞いての耳コピ。
- **アレンジ**：クリップとテイク、くり返し、切る ・ つなげる、フォルダ、マーカー、区間ごとの移動と並べかえの試し聞き、テンポと拍子の変更、コードの帯と歌詞の帯、プラグインのトラックのフリーズ、鍵盤のトラックを音にすること。
- **歌と音のクリップ**：声を録る、音のファイル（wav、mp3、flac、ogg、aiff）を入れる。曲のテンポに合わせてのび縮みさせる、音の高さを変える、声をスケールへ寄せる、1 音ずつ直す、ハモリを作る、何回か録ったテイクのいいところをつなぐ（「いいとこ取り」）。チューナーと、歌いながら聞く音だけにかける効果。
- **ミキサー**：11 個の内蔵エフェクト（4 バンドの EQ、コンプレッサー、リバーブ、ディレイ、コーラス、リミッター、ゲート、ディエッサー、サチュレーション、マルチバンドコンプ、ダイナミック EQ）、プリセット、サイドチェイン、8 本までのリターン、声の音、仕上げのメーター（LUFS、トゥルーピーク）、参考曲、残したミックス、ミュートのセット、オートメーション。
- **音色**：最初から入っている 31 の音色、SF2 と SFZ のファイル、自分の音のファイルから作った音色、VST3 と LV2 のプラグイン。プラグインは meloet とは別のプロセスで動くので、プラグインが止まっても meloet と曲は無事です。
- **書き出しと読みこみ**：wav、flac、mp3（128〜320 kbps）、MIDI のファイル。曲ぜんぶ、ループの所、トラックごとに、そのままか −14 LUFS に合わせて書き出せます。ほかの音楽ソフトへ渡すためのファイル、曲を 1 つのフォルダに詰めることもできます。MIDI のファイルも読みこめます。
- **取り消し**：どの変更も 1 手ずつ取り消せます。取り消しの履歴、そこから作る型（マクロ）、雛形、meloet が急に止まったあとのなおすためのファイル。
- **キー**：操作を名前でさがして実行（Ctrl Shift P）、キーの一覧で自分のキーを決める、鍵盤のつまみで動かす、Mackie Control を送る鍵盤のボタンとフェーダー。
- **画面**：日本語と英語、6 つの色のテーマ、拡大率 100 % と 125 %。
- **AI との連携**：Claude などの AI のアプリが曲を読んで助言し、頼めば曲を直します（[AI との連携](#ai-との連携)）。

ぜんぶの一覧は、画面のどこにあるかとキーもつけて、[meloet でできること](docs/user/features.ja.md)にあります。

## meloet の考えかた

- meloet は、MIDI 鍵盤を手にしたばかりの人のためのものです。鍵盤をつなぎ、音の出口をえらべば、すぐに弾けます。
- 弾いた音は、聞こえていた所に置かれます。鍵盤を押したときに耳に届いていた位置です。
- どの変更も 1 手ずつ取り消せて、どの手にも戻れます。
- 画面のことばは、音楽でよく使われる名前のままです。はじめて見ることばは、マウスを止めると説明が出ます。
- プラグインは meloet とは別に動き、保存していない変更はなおすためのファイルに残ります。何かが止まっても、曲は無事です。
- AI は自分の音楽を作るための道具で、代わりに音楽を作るものではありません。

## かんたんな使いかた

1. 鍵盤をつなぎます。USB でつなぐのは、meloet を起動する前でも後でもかまいません。はじめてのときは「音をどこから鳴らしますか」と聞かれるので、<kbd>↑</kbd> <kbd>↓</kbd> で音の出口をえらび、<kbd>Enter</kbd> で決めます。出口はあとから音の設定（<kbd>Ctrl</kbd> <kbd>,</kbd>）で変えられます。
2. 新しいトラックの音色をえらびます。<kbd>P</kbd> を押すと、棚が「新しいトラックの音源をえらぶ」としてひらきます。見出しだけがならんでいるときは、見出しをクリックしてひらきます（「最初から入っているもの」、つづけて「ピアノ ・ 鍵盤」などのまとまり）。<kbd>↑</kbd> <kbd>↓</kbd> かクリックで行をえらび、鍵盤を弾くと、その音色を試し聞きできます（<kbd>Space</kbd> か行の ▶ で、その音色のサンプルが鳴ります）。<kbd>Enter</kbd> を押すと、その音色の新しいトラックができて、鍵盤はその音色で鳴ります。棚はひらいたままですが、キーは曲にもどり、<kbd>Space</kbd> でまた曲を再生 ・ 停止できます（棚をクリックすると、また棚がキーを受けます）。
3. 録音します。<kbd>R</kbd>（か ● のボタン）で、えらんでいるトラックに録音し、<kbd>Space</kbd> で止めます。<kbd>L</kbd> でループがオンになり、ループが 1 回まわるごとにテイクが 1 つできます。「重ねる」をオンにしておくと、同じテイクに足していきます。<kbd>C</kbd> でメトロノームをオン ・ オフします。
4. ノートを直します。<kbd>E</kbd> でピアノロールがひらきます。道具は「選ぶ」（<kbd>1</kbd>）、「書く」（<kbd>2</kbd>）、「消す」（<kbd>3</kbd>）の 3 つです。<kbd>Q</kbd> で、えらんだノートをクオンタイズします。
5. 音量などを整えます。<kbd>M</kbd> でミキサーがひらきます。
6. 取り消します。<kbd>Ctrl</kbd> <kbd>Z</kbd> で取り消し、<kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>Z</kbd> でやりなおします。<kbd>H</kbd> で取り消しの履歴が出ます。
7. 保存して書き出します。<kbd>Ctrl</kbd> <kbd>S</kbd> で曲を保存し、<kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>E</kbd> で書き出し（wav、flac、mp3、MIDI）をひらきます。

- キーの一覧: meloet の「ヘルプ」▸「キーの一覧」、または [`docs/spec/4-keys.md`](docs/spec/4-keys.md)（英語）
- 鍵盤、音の素材の包み、プラグイン、音が出ないときのこと: [利用者向けの案内](docs/user/README.ja.md)

## Windows のプラグイン（Wine で動かす）

Ubuntu だけの、試験的な機能です。Ubuntu の meloet で、64 ビットの Windows 用の VST3 プラグインも、Wine を通して使えます。

1. Wine 11 以降を自分で入れます（[WineHQ](https://www.winehq.org/) からなど）。meloet は Wine を入れません。`PATH` にある `wine` を使います。
2. プラグインの Windows 用のインストーラーを、meloet 用の Wine の置き場（プレフィックス）で動かします。

   ```bash
   WINEPREFIX=~/.local/share/meloet/wine wine <インストーラー.exe>
   ```

3. meloet を起動しなおします。プラグインが見つかり、棚の「あとから入れたもの」にならびます（meloet を起動したときに、この置き場がもうあったなら、「もう一度スキャン」でも見つかります）。

- 自分の Wine のプレフィックス（`~/.wine` など）にもう入れてあるプラグインを使うときは、`MELOET_WINE_PREFIX=$HOME/.wine meloet` と打って起動します。meloet はそのプレフィックスをそのまま使い、中に何も書きこみません。
- Wine が入っていても、Windows 用のプラグインが見つかるまで、meloet は Wine を動かしません。使わないようにするときは、`MELOET_WINE_HOST=0 meloet` と打って起動します。
- 使えるのは 64 ビットの VST3 だけです。プラグインの窓は、meloet とは別の窓でひらきます。
- プラグインの窓から、ノートを meloet へドラッグできます。マウスのボタンを離した所の鍵盤のトラックに入ります。
- メーカーのアプリが動いている間だけ読みこめるプラグインもあります。たとえば UJAM のプラグイン（Virtual Pianist VOGUE など）は、UJAM App が動いている間だけ読みこめます。

## AI との連携

試験的な機能です。MCP という約束で話せる AI のアプリ（Claude Code や Claude Desktop など）から、動いている meloet を使えます。AI にできることは次のとおりです。

- 曲を読んで、助言する。
- 頼まれたら、曲に書く（ノート、クリップ、トラック、ミキサー、エフェクト、プラグインの設定とプリセット、オートメーション、テンポ、マーカー、コード、歌詞、保存 ・ ひらく ・ 書き出し）。書いた物は取り消しの履歴に 1 手ずつ出るので、取り消せます。
- MIDI のファイルを読みこむ ・ 書き出す。
- 書き出した音を調べて、音の大きさ、高い音 ・ 低い音のどのあたりが鳴っているか、2 つのトラックがぶつかっている所などを数で伝える。音色を知るために、1 つの音だけを書き出すこともできます。

えらんだ所を AI に見せたり（「編集」▸「AI に見せる…」）、AI の案を聞いてからもらったりもできます。AI が使える道具は 145 個で、一覧は [`docs/development/ai-tools.md`](docs/development/ai-tools.md)（英語）にあります。

### オンにして、AI のアプリに登録する

1. meloet で「音の設定…」▸「くわしい設定」の「AI とつなぐ」をオンにします（はじめはオフです）。つなげるのは、この PC で同じユーザーが動かしているアプリだけです。ほかの人や、インターネットからはつなげません。
2. AI のアプリに meloet を登録します。Claude Code では端末で次を 1 回打ちます。

   ```bash
   claude mcp add --transport stdio --scope user meloet -- /usr/bin/meloet-mcp
   ```

   Claude Desktop では `~/.config/Claude/claude_desktop_config.json` に次を書き、Claude Desktop を起動しなおします（ほかの物がもう書いてあるときは、`mcpServers` の中に `meloet` の行を足します）。

   ```json
   {"mcpServers": {"meloet": {"command": "/usr/bin/meloet-mcp"}}}
   ```

   Windows では、橋は `%LOCALAPPDATA%\Programs\meloet\meloet-mcp.exe` です。Claude Code では、コマンドプロンプトで次を 1 回打ちます。

   ```bat
   claude mcp add --transport stdio --scope user meloet -- "%LOCALAPPDATA%\Programs\meloet\meloet-mcp.exe"
   ```

### 使う前に読んでください

- AI は自分の音楽を作るための道具として使ってください。AI だけで作った音楽はおすすめしません。meloet は、あなたが音楽を作るための道具です。AI には助言や、手間のかかる直しを任せてください。
- 曲のデータは外に送られます。AI が曲から読んだ物（ノート、テンポ、ミキサーの設定、書き出した音から測った数など）は、AI のアプリを通して、その AI を動かしている会社のサーバーに送られます。何が送られ、どう使われるかは、AI のアプリの決まりによります。それでよいときだけ、AI との連携をオンにしてください。
- AI のために書き出した音のファイルは、同じユーザーだけが読める一時フォルダ（Ubuntu では `/tmp/meloet-ai-<ユーザーの番号>`、Windows ではユーザーの一時フォルダの中の `meloet-ai-<番号>`）に置かれます。1 時間たつか、「AI とつなぐ」をオフにするか、meloet を終えると消えます。
- 録音中と書き出し中は、AI は曲を変えられません。保存していない変更があるときは、AI は別の曲をひらきません。

くわしくは[利用者向けの案内](docs/user/README.ja.md#ai-とつなぐ)の「AI とつなぐ」にあります。

## 不具合の報告と問い合わせ

不具合や質問は、[GitHub の Issues](https://github.com/wintermaples/meloet/issues) に書いてください。次のことを書いてもらえると助かります。

- meloet の版（「ヘルプ」▸「meloet について」）と、Windows か Ubuntu の版
- したこと、そうなると思っていたこと、実際に起きたこと
- ログ: Ubuntu では、端末で `meloet` と打って起動し、そこに出た文を写してください。Windows では、meloet を閉じてから、コマンドプロンプトで次を打って起動します。デスクトップの `meloet.log` に書かれるので、それを添えてください。

  ```bat
  "%LOCALAPPDATA%\Programs\meloet\meloet.exe" 2> "%USERPROFILE%\Desktop\meloet.log"
  ```

## 開発に参加する

meloet の作りかたの決まり（ブランチ、プルリクエスト、確かめかた、`main` に入れる物）は [`CONTRIBUTING.md`](CONTRIBUTING.md)（英語）にあります。開発できる環境は Ubuntu 24.04 以降と Windows 11 です。下は Ubuntu の場合です。Windows は [`docs/development/windows.md`](docs/development/windows.md)（英語）を見てください。

```bash
cargo fetch --locked                       # どの OS のクレートも取っておきます。画面のビルドがネットなしで一覧を作ります
(cd ui && npm ci && npm run build)
cargo build --release -p meloet-plughost   # プラグインホスト。`-p meloet-app` だけではビルドされません
cargo run --release -p meloet-app
scripts/check-all.sh
```

準備、確かめかた、deb の作りかた、開発用の道具は、[`docs/development/`](docs/development/README.md)（英語。OS ごとの案内は [Ubuntu](docs/development/ubuntu.md)、[Windows](docs/development/windows.md)）にあります。

## ライセンス

コードのライセンスは Mozilla Public License 2.0（[`LICENSE`](LICENSE)）です。

> This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

0.8.0 までの版は、MIT か Apache-2.0 でした。

フォントの IBM Plex は OFL-1.1 です。音の素材は CC0、CC BY、MIT のどれかです。音の素材の包みと部品の帰属表示は、[`NOTICE`](NOTICE) と、アプリの「meloet について」にあります。

## 免責事項

- meloet は、上のライセンスに書かれているとおり、何の保証もなく「そのまま」提供されます。meloet を使って起きた損害（曲や録音が失われることを含みます）について、作者は責任を負いません。大事な曲は写しをとっておいてください。
- meloet といっしょに使うプラグイン、SF2 と SFZ のファイル、AI のアプリは、ほかの人や会社が作った物で、それぞれの決まりに従います。それらの動きや、データの扱いについては、提供している人や会社が責任を持ちます。
- AI の助言や直しは、まちがっていることがあります。自分で確かめてください。
- この文書に出てくる会社名や製品名は、それぞれの会社の商標か登録商標です。
