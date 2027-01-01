# Y-View

**An image viewer that holds what you see, not what you opened.** Open a picture, walk through its folder, zoom, turn, and do the few things you do with a file, without a photo library in the way.

![Y-View showing a picture, with the thumbnails of its folder](docs/images/y-view_main.png)

## Why Y-View

- **Light on memory.** A picture is decoded at the size shown, and a zoomed one
  only for the part on screen: the memory follows the window, not the
  megapixels or the number of files. You choose what else is held.
- **Small and native.** One executable. No runtime, no background service, no database, no network, no account.
- **Never damages a file.** Viewing writes nothing to your pictures. Turning and flipping change the view only.
- **Portable.** Drop `y-view.xml` next to `y-view.exe` and take it with you.
- **Yours.** Keys, mouse wheel, background, thumbnails and tabs are all settings, with a [settings app](../y-view-config/README.md) if you would rather not edit XML.

## What it does

| | |
| --- | --- |
| **Formats** | JPEG, PNG, GIF, BMP, TIFF, ICO, JPEG XR, DDS; WebP, HEIC, AVIF, JPEG XL and camera RAW when Windows has their codec |
| **Looking** | fit, fill, fit width, 100 %, zoom at the pointer, drag to move, full screen, camera orientation applied |
| **Browsing** | a grid of thumbnails with places and folder tree, back and forward, filter, type a path, sorting, the folder followed as it changes |
| **Tabs** | several pictures and folders, pinned tabs, drag a tab out to its own window; they come back at the next start |
| **Files** | delete to the recycle bin, rename, copy the file, the picture or its path, open with, show in Explorer or [Y-Plore](../y-plore/README.md), properties |
| **Clipboard** | paste a picture in a new tab and save it as PNG; an unsaved one is kept through a shutdown |

Every action has a key, and you can give it another one.

## Get it

Y-View runs on Windows 10 and 11. It comes with Ypo-Lite's installer and portable zip, on the [releases page](https://github.com/ypo-lite/ypo-lite/releases); see [Install](../../README.md#install).\
The installer adds Y-View to the **Open with** menu of pictures; it does not take over your default viewer. The settings app also needs the Windows App Runtime.

Or build it from source:

```sh
cargo build --release -p y-view
cargo build --release -p y-view-config   # the settings app, optional
```

## Why reinvent the wheel?

Yet another rewrite of *photo*, etc.

Once again, Windows already provide the software, which can do *too much* than just a small image viewer. And yet, we found a lot of good and supported image viewer apps.\
As the rest of `Ypo-Lite` apps, the main goal of `Y-View` is to be light and not provide (too much) unwanted features:
* Not an image editor
* No cloud integration
* Not an organizer (no rating of images, etc)
* Integrated browser via `y-explorer`, avoid the loading of side system dlls

The system gives us the needed function to decode images (and encode `PNG`), that's mostly all we need for `Y-View`!

## Documentation

| | |
| --- | --- |
| [User manual](docs/user-manual.md) | how to use Y-View |
| [Configuration reference](docs/configuration.md) | every setting of `y-view.xml`, and every command |
| [Settings app](../y-view-config/docs/user-manual.md) | the same, on screens |
| [Development](docs/development.md) | how the code is organised; [design notes](docs/design/) |

Y-View is part of [Ypo-Lite](../../README.md).
