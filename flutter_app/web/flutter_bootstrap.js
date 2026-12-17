{{flutter_js}}
{{flutter_build_config}}

// Pin CanvasKit/Skwasm runtime assets to the local bundled `canvaskit/` directory so the Web build
// runs 100% offline with zero third-party CDN requests (`gstatic.com` / `unpkg.com`).
_flutter.loader.load({
  config: {
    canvasKitBaseUrl: 'canvaskit/',
  },
});
