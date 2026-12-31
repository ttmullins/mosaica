# Mosaica

A Windows desktop app for overlay mosaic crochet, written in Rust. It turns pictures into
patterns you can work, lets you change the yarn colors, and keeps your place while you crochet.

![The pattern library](screenshots/library.png)

| Pattern page | Create from image | Focus view while you crochet |
| --- | --- | --- |
| ![](screenshots/pattern.png) | ![](screenshots/create.png) | ![](screenshots/follow.png) |

## Build and run it

There is no ready-made download yet. On Windows 10 or 11:

1. Install Rust from https://rustup.rs. If it offers to install the Visual Studio C++ Build Tools,
   accept, because Rust needs them on Windows.
2. Download the code. Either press **Code > Download ZIP** on GitHub and unzip it, or, with Git:

       git clone https://github.com/ttmullins/mosaica.git

3. Open a terminal in the `mosaica` folder and run:

       cargo run --release

The first build downloads the libraries it uses and takes a few minutes. After that, start the app
with `target\release\mosaica.exe`. If the build says your Rust is too old, run `rustup update`; it was
last built with Rust 1.100. Mac and Linux have not been tried.

Everything works without an account or key, except browsing Ravelry inside the app.

## Turn a picture into a pattern

1. Open **Create from image** and choose a picture, or drop one on the window.
2. Crop it, then pick a width and yarn weight. The finished size updates as you go.
3. Pick a style. The app suggests Illustration or Bold shapes when the picture opens.
   - **Illustration** redraws a photo as simple shapes with textures.
   - **Photographic** mixes the yarns stitch by stitch to match the photo's light and shade. It looks
     best from a few steps back, at 150 stitches or more.
   - **Bold shapes** suits logos and drawings, **Photo shading** is a regular dot pattern, and
     **Outlines** keeps only the edges.
4. Choose **Two yarns** or **Many yarns**. Only two yarns can show in the same rows, so many-yarn
   pictures change color in bands from bottom to top.
5. Press **Use this pattern**.

Every chart can be worked: no mosaic dc sits on row 1 or 2, on an edge stitch, or directly above
another. The match figure (not shown for Photographic) is the share of cells that came out as drawn, not how much the design looks like the photo. Simple
pictures with strong contrast work best. Fine detail needs more stitches.

## Everything else

- **Pattern library**: 41 original designs. 29 are full-blanket pictures up to 201 x 249 stitches,
  and 12 are repeats in four sizes. Favorites, filters, and **Surprise me** for a generated design.
- **Pattern page**: fabric preview, chart and written rows. Change colors, edit stitches, paint,
  undo, switch to the reversible version, and export to PDF, picture or text.
- **My projects**: Focus (one stitch group at a time), Chart and Row list share one position.
  Includes a stitch counter, timer, reminders (right-click a chart stitch), notes and photos.
- **Import a pattern**: reads written rows from a PDF, a text file or pasted text, and points out
  rows that do not add up. It also reads charts that a PDF draws with an X in every tall stitch, and
  joins charts spread over several pages by their printed row and stitch numbers. It understands designers' own short names (such as `F = FLODC2D`), rows
  that carry only a number, and edge stitches that are left out. Scanned pages and charts saved as photos cannot be read.
- **Learn**: animated lessons and a US/UK stitch guide.
- **Settings**: left-handed, US/UK terms, inches or centimeters, dark mode, scrolling ring.

Keys in Focus: Space or Right for the next group, Left to go back. Rings that act as a mouse wheel,
arrow keys or Page Up/Down work once **Scroll wheel and scrolling rings** is on in Settings.

## Get more patterns without a new version

**Get more patterns** adds catalogs. A catalog is a web address, a public GitHub repository or a
folder, holding an `index.json` list and one file per pattern. Mosaica copies the patterns into your
library, checks for changes when it opens, and keeps them available offline.

- To try it, choose the `catalog` folder next to this file. It has four designs that are not built in.
- To add to a catalog, open any pattern and choose **Export > Add to a catalog folder**. Everyone
  using that catalog gets it the next time they check.
- A folder of loose pattern files works too, and you can drop a single pattern file on the window.

## Browse Ravelry

**Browse Ravelry** searches Ravelry's crochet patterns inside the app, with photos, prices, ratings,
yarn and the designer's notes. It needs a free key that you make once:

1. Open https://www.ravelry.com/pro/developer and sign in. The first time, Ravelry asks you to create
   a free Pro account. Choose Developer as its purpose.
2. Create an app there, then add credentials of the kind **Basic Auth: read only**.
3. Type the key's user name and password into **Browse Ravelry** and press **Connect**.

It starts on mosaic crochet blankets, most popular first. Change **Project** for pillows, bags and so
on, press an idea such as Animals, or use the filters: **Mosaic only**, **Says overlay**, **Free only**
and **PDF on Ravelry**.

**Get the pattern** opens the download or shop page in your browser. Save the PDF to your Downloads
folder and Mosaica imports it by itself, whichever page you are on. It looks for new PDFs there for
30 minutes. Written rows and charts with X marks can be read; scanned charts cannot.

### Direct downloads

To skip the browser, press **Turn on direct downloads**. Ravelry only gives files to apps you sign in
to, so this needs a second key:

1. On the same developer page, add credentials of the kind **OAuth 2.1**, with the redirect address
   `http://localhost:38117/ravelry`.
2. Type the client ID and secret into Mosaica, press **Sign in with Ravelry** and approve it in your
   browser.

After that, free patterns kept on Ravelry and ones you have bought there come in with one press.
Getting a free one adds it to your Ravelry library. Patterns for sale are still bought in the browser,
and patterns kept on a designer's own website are still saved from there.

The keys and sign-in are kept in plain files, `ravelry-key.json` and `ravelry-account.json`, in the
app's settings folder on this computer. They are not put in your shared folder. **Disconnect**
removes both from this computer.

## Your files

Patterns and projects are kept in `Documents\Mosaica`. To share them between computers, choose a
folder inside OneDrive, Dropbox or Google Drive in Settings on each one. If both computers change
the same thing, both versions are kept. Deleted items go to the `trash` folder in there.

Yarn amounts are estimates. Crochet a swatch and enter your gauge before buying for a big blanket.

## For developers

- `src/pattern.rs`: what a chart is, and the rules that keep it workable
- `src/convert.rs`, `src/woodcut.rs`, `src/photo.rs`: pictures to patterns
- `src/written.rs`, `src/chartpdf.rs`, `src/pdf.rs`: reading and writing patterns
- `src/library.rs`, `src/scenes.rs`, `src/art.rs`: the built-in designs
- `src/ravelry.rs`, `src/ravelry_account.rs`: Ravelry search and downloads
- `src/app/`: the screens

`cargo test` also runs a whole session through the real interface, with a pretend Ravelry.

    cargo test
    cargo run --release --example starter_catalog -- catalog
    cargo run --release --example starter_catalog -- check ADDRESS

Set `MOSAICA_DIR` to use a different data folder, and `MOSAICA_SHOTS` to save pictures of every
screen while the interface test runs.

## License

[MIT](LICENSE). The built-in designs are covered too. Patterns you import or get from Ravelry still
belong to their designers.
