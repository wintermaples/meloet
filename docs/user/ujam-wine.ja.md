# UJAM App を meloet の Wine で動かす手順（Ubuntu）

UJAM App（UJAM VOGUE などのプラグインを入れるアプリ）を、meloet が Windows のプラグインを読む Wine の置き場（プレフィックス）に入れて、meloet から UJAM のプラグインを使えるようにする手順。UJAM App 1.2.13、Wine 12.0-rc1（winehq-devel）で確かめた手順をもとにしている。

meloet が Windows のプラグインをどう動かすかは、[使いかた](README.ja.md#windows-のプラグインwine-で動かす)の「Windows のプラグイン」にある。

## 0. meloet が使う Wine と置き場

この手順のコマンドは、どれも meloet と同じ Wine と同じ置き場で動かす。

- 置き場：`~/.local/share/meloet/wine`（`XDG_DATA_HOME` を決めていれば、その下の `meloet/wine`）。以下のコマンドはどれも `WINEPREFIX=~/.local/share/meloet/wine` を付けて動かす。`XDG_DATA_HOME` を決めているときは、そのパスに読み替える。
- Wine：`PATH` にある `wine`（11 以降）。meloet を `MELOET_WINE=<wine のパス>` で起動しているときは、以下の `wine` と `wineserver` も同じ Wine のもの（たとえば `/opt/wine-stable/bin/wine` と `/opt/wine-stable/bin/wineserver`）に読み替える。1 つの置き場では 1 つの Wine しか動かせず、版のちがう Wine で UJAM App を動かすと、meloet の側のプラグインが読みこめなくなる。
- 置き場の中の Windows の場所は `~/.local/share/meloet/wine/drive_c/` が `C:\` にあたる。以下で `C:\...` と書いたパスはこの中にある。

自分の `~/.wine` にもう UJAM を入れてあり、そちらをそのまま使いたいときは、この手順は要らない。`MELOET_WINE_PREFIX=$HOME/.wine meloet` で起動すればよい（meloet はそのプレフィックスに何も書きこまない）。

## 1. Wine を入れる

WineHQ のリポジトリから winehq-devel を入れる（Wine 11.0 でも同じ手順で動いた）。手順は WineHQ の Ubuntu 向けページ（https://gitlab.winehq.org/wine/wine/-/wikis/Debian-Ubuntu）に従う。

```bash
wine --version
```

`wine-11.0` 以降と出ればよい。

## 2. meloet 用の置き場を作る

置き場がまだないときは、meloet が作るときと同じ指定で作る（Mono と Gecko を入れるか聞かれず、Wine のメニュー項目も作られない）。

```bash
WINEPREFIX=~/.local/share/meloet/wine WINEARCH=win64 \
  WINEDLLOVERRIDES="mscoree,mshtml=;winemenubuilder.exe=d" wineboot -u
```

置き場がもうあるとき（meloet が Windows のプラグインをスキャンしたことがあるときなど）は、この手順はとばす。ここで作った置き場は、meloet がはじめて Windows のプラグインをスキャンするときに、もう一度 `wineboot -u` で整える（数十秒かかる。1 回だけ）。

## 3. インストーラーを動かす

UJAM のサイトから `UJAM Setup <版>.exe` を落とし、PowerShell と Wine のメニュー作りを無効にして実行する。

```bash
WINEPREFIX=~/.local/share/meloet/wine \
  WINEDLLOVERRIDES="powershell.exe=d;winemenubuilder.exe=d" \
  wine ~/Downloads/"UJAM Setup 1.2.13.exe"
```

PowerShell を無効にする理由：インストーラー（electron-builder 製）は「UJAM が起動中か」を PowerShell で調べる。Wine の powershell.exe は中身を実行せず、何を渡しても終了コード 0（＝見つかった）を返すため、そのままだと必ず「UJAM is running」で止まる。無効にすると判定が「起動していない」側になり、先に進む。UJAM App が自分を更新するときに同じ表示が出たら、同じ指定を付けて起動する。

メニュー作りを無効にする理由：Wine はインストールのたびに `~/.local/share/applications/wine/Programs/UJAM.desktop` などのメニュー項目を作る。このメニュー項目は `--disable-gpu` を付けずに起動するので使えない。また、`~/.wine` にも UJAM を入れてあると、同じ名前のファイルを上書きしてしまう。

入る場所：`~/.local/share/meloet/wine/drive_c/Program Files/UJAM/UJAM/UJAM.exe`

## 4. UJAM App を起動する

GPU を使わない指定を付けて起動する。

```bash
WINEPREFIX=~/.local/share/meloet/wine wine "C:\Program Files\UJAM\UJAM\UJAM.exe" --disable-gpu
```

理由：UJAM App は Electron 43（Chromium 150）製。GPU での描画を Wine の D3D11 の上で行うと、`fixme:dxgi:d3d11_swapchain_Present1 Ignored present parameters` が出続けて応答がなくなる。`--disable-gpu` を付けると CPU で描くようになり、固まらない。

UJAM のプラグイン（VOGUE など）は、UJAM App が動いている間だけ読みこめる。meloet で UJAM のプラグインを使うときは、先にこのコマンドで UJAM App を起動しておく。

固まったあとに起動し直すときは、残った GPU プロセスを先に止める。

```bash
WINEPREFIX=~/.local/share/meloet/wine wineserver -k
```

これはこの置き場で動いている Wine のプログラムをすべて止める。meloet が読みこんでいる Windows のプラグインも止まるので、先に meloet を閉じておく。

## 5. ログイン用の ujam:// リンクを受け取れるようにする

UJAM App のログインは、ブラウザーで認証したあと `ujam://...` のリンクでアプリに戻る方式。UJAM は Wine の中（レジストリの `HKCU\Software\Classes\ujam`）にだけ受け取り口を登録し、Wine は URL の受け取り口を Linux 側に伝えない。そのままだと Firefox でリンクを押しても何も起きない。

Linux 側に受け取り口を作る。まず、リンクを meloet の置き場の UJAM.exe に渡すスクリプト `~/.local/bin/ujam-url-handler` を作る。`XDG_DATA_HOME` を決めているときや、`MELOET_WINE` で別の Wine を使っているときは、`WINEPREFIX` と `wine` をそれに合わせる。

```sh
#!/bin/sh
# Hands a ujam:// link to UJAM App under Wine, in meloet's Wine prefix. Output goes to a
# file because Electron fails with "open EISDIR" on the stdio a desktop launch gives it.
prefix="$HOME/.local/share/meloet/wine"
log="${XDG_CACHE_HOME:-$HOME/.cache}/ujam-url.log"
WINEPREFIX="$prefix" exec wine "$prefix/drive_c/Program Files/UJAM/UJAM/UJAM.exe" --disable-gpu "$1" </dev/null >>"$log" 2>&1
```

```bash
chmod 755 ~/.local/bin/ujam-url-handler
```

出力をファイルに向ける理由：ブラウザーからリンク経由で起動されると、UJAM（Electron）は標準出力・標準エラーを開くところで「A JavaScript error occurred in the main process / Error: open EISDIR」のダイアログを出して止まる。出力を普通のファイルに向けると起きない。

`~/.wine` 用に同じスクリプトを作ってあるときは、上の中身で置きかえる。`ujam://` のリンクを受け取れるのは 1 か所だけなので、以後のログインは meloet の置き場の UJAM App に戻る。

次に `~/.local/share/applications/ujam-url.desktop` を次の中身で作る（`/home/<ユーザー>` は自分のホームに読み替える）。

```ini
[Desktop Entry]
Type=Application
Name=UJAM (ujam:// links)
Exec=/home/<ユーザー>/.local/bin/ujam-url-handler %u
MimeType=x-scheme-handler/ujam;
NoDisplay=true
Terminal=false
```

`ujam://` の行き先をこのファイルに決める（`~/.config/mimeapps.list` に 1 行増える）。

```bash
xdg-mime default ujam-url.desktop x-scheme-handler/ujam
```

```bash
update-desktop-database ~/.local/share/applications
```

確かめる（`ujam-url.desktop` と出ればよい）。

```bash
xdg-mime query default x-scheme-handler/ujam
```

UJAM App を起動したままリンクを押すと、2 つ目の UJAM.exe がリンクを動いている方に渡して終わる。Firefox は初回だけ、どのアプリで開くかを聞いてくることがある。

## 6. 音源（VOGUE など）のインストールが「失敗」になるとき

UJAM App で VOGUE（Virtual Pianist の音源）を入れると、ダウンロードと展開までは進むのに「Failed to install VOGUE. Please make sure to grant permission and have your DAW closed.」と出て止まる。`%APPDATA%\ujamapp\combined.log`（`~/.local/share/meloet/wine/drive_c/users/<ユーザー>/AppData/Roaming/ujamapp/combined.log`）には `Installation state is not "installed" after installation.` と残る。

原因：zip で配られる製品は、`%TEMP%\<製品名>`（例 `C:\users\<ユーザー>\AppData\Local\Temp\VP-VOGUE`）に展開したあと、同梱の `PluginInstallHelper.exe` を `powershell.exe Start-Process ... -Verb runAs` で起動して `C:\ProgramData\UJAM\<製品名>` へ移す。Wine の powershell.exe は何も実行せずに終了コード 0 を返すので、ヘルパーが動かず、中身が一時フォルダーに残ったままになる。UJAM App は `C:\ProgramData\UJAM\<製品名>\assets\buildInformation.json` があるかで「入った」と判断するため、失敗と表示する（Virtual Pianist 本体のような .exe のインストーラーで配られる製品は、この経路を通らないので入る）。

直し方：UJAM App が展開を終えて失敗を表示したあと（一時フォルダーに `<製品名>_part1.blob` などがある状態で）、ヘルパーを自分で起動する。VOGUE の例：

```bash
WINEPREFIX=~/.local/share/meloet/wine wine \
  'C:\Program Files\UJAM\UJAM\resources\tools\win\ujam-install-helper\PluginInstallHelper.exe' \
  '--install-products=C:\users\'"$USER"'\AppData\Local\Temp\VP-VOGUE|VP-VOGUE' \
  '--vst-path=C:\Program Files\VSTPlugins\UJAM' \
  '--blobPath=C:\ProgramData\UJAM\VP-VOGUE' \
  '--pluginFormats=vst2_vst3_aax' \
  '--installationPath=C:\ProgramData\UJAM\VP-VOGUE'
```

`Installation of zips finished with code 0` と出れば終わり（`Could not find key ContentVersion` という警告は出ても問題ない）。中身は一時フォルダーから `C:\ProgramData\UJAM\VP-VOGUE` に移る。そのあと UJAM App を起動し直すと、入った製品として認識され、ライセンスの有効化も起動時に行われる。

ほかの製品では `VP-VOGUE` の部分を、一時フォルダーにできたフォルダー名に置き換える。`--vst-path` と `--pluginFormats` は UJAM App の設定（`%APPDATA%\ujamapp\settings.json` の `vstInstallDir` と `pluginFormats` を `_` でつないだもの）に合わせる。

失敗扱いのままなので、ダウンロードした zip（`C:\users\<ユーザー>\Downloads\UJAM\VP-VOGUE_any_241.zip` など）は自動では消えない。入ったのを確かめたら手で消してよい。

## 7. meloet で使う

meloet が読むのは 64 ビットの VST3 で、置き場の次の 2 か所をスキャンする。

- `C:\Program Files\Common Files\VST3`（`~/.local/share/meloet/wine/drive_c/Program Files/Common Files/VST3`）
- `C:\users\<ユーザー>\AppData\Local\Programs\Common\VST3`

UJAM のプラグインがここに入っているかを確かめる。

```bash
ls ~/.local/share/meloet/wine/drive_c/Program\ Files/Common\ Files/VST3
```

1. 手順 4 のコマンドで UJAM App を起動しておく。
2. meloet を起動しなおす。プラグインが見つかり、棚の「あとから入れたもの」にならぶ（meloet を起動したときに置き場がもうあったなら、「もう一度スキャン」でも見つかる）。
3. 棚から UJAM のプラグイン（Virtual Pianist など）をトラックに入れる。プラグインの窓は、meloet とは別の窓でひらく。

## 困ったとき

- 「UJAM is running」で止まる：手順 3 の `WINEDLLOVERRIDES` を付け忘れていないか。本当に動いている UJAM があるなら `WINEPREFIX=~/.local/share/meloet/wine wineserver -k`（meloet を閉じてから）。
- 起動して固まる：`WINEPREFIX=~/.local/share/meloet/wine wineserver -k` のあと手順 4 のコマンドで起動し直す。
- ログインが戻ってこない：`xdg-mime query default x-scheme-handler/ujam` が `ujam-url.desktop` を返すか、スクリプトの置き場と UJAM.exe のパスが合っているかを見る。受け取り口が動いたときの出力は `~/.cache/ujam-url.log` にある。
- 音源のインストールが失敗と出る：手順 6。
- meloet の棚に出てこない：手順 7 の場所に `.vst3` があるか。UJAM App を入れたのが `~/.wine` など別の置き場になっていないか（コマンドの `WINEPREFIX` を付け忘れると `~/.wine` に入る）。
- meloet で読みこめない、または読みこむところで止まる：UJAM App が同じ置き場で動いているか（手順 4）。UJAM App と meloet が同じ Wine を使っているか（手順 0）。
