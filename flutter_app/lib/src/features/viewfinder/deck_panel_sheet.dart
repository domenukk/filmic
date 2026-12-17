import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/theme/filmic_colors.dart';

/// Dismissible wrapper for the single viewfinder deck panel slot (manual dials,
/// camera tools or live scopes).
///
/// Renders a small centred grabber above [child] that closes the panel on tap,
/// with the panel's [title] engraved at the left of that same header row so
/// the photographer always sees which sheet just opened,
/// and follows a downward drag anywhere on the panel: releasing after
/// [LayoutConstants.deckPanelDismissDistance] or with a downward fling faster
/// than [LayoutConstants.deckPanelDismissVelocity] calls [onDismiss]; shorter
/// drags snap back. Panel-internal controls only use horizontal drags, so the
/// vertical recognizer never competes with dials or scroll strips.
class DeckPanelSheet extends StatefulWidget {
  const DeckPanelSheet({
    super.key,
    required this.child,
    required this.onDismiss,
    this.grabberKey,
    this.title,
    this.surfaceColor = FilmicColors.dialDeckSurface,
    this.showGrabberPill = true,
  });

  /// Height of the header row above the panel content: the full grabber row
  /// when the centered pill is shown, otherwise a slim hit strip.
  static double headerHeight({
    required bool showGrabberPill,
    bool hasTitle = false,
  }) =>
      showGrabberPill
          ? LayoutConstants.deckPanelGrabberHeight
          : LayoutConstants.deckPanelCompactGrabberHitHeight;

  final Widget child;
  final VoidCallback onDismiss;
  final Key? grabberKey;

  /// Short panel name shown in the header row (`CAMERA TOOLS`).
  final String? title;
  final Color surfaceColor;

  /// Whether to paint the rounded horizontal pill bar above [child].
  ///
  /// Floating tablet/desktop HUD clusters render their own drag handle above
  /// the entire capsule, so suppressing the inner duplicate pill avoids two
  /// identical bars stacked right above each other while keeping the tap and
  /// swipe-down dismissal affordances active.
  final bool showGrabberPill;

  @override
  State<DeckPanelSheet> createState() => _DeckPanelSheetState();
}

class _DeckPanelSheetState extends State<DeckPanelSheet> {
  double _dragOffset = 0.0;

  void _onDragUpdate(DragUpdateDetails details) {
    final next = (_dragOffset + details.delta.dy).clamp(
      0.0,
      LayoutConstants.deckPanelDragFadeDistance,
    );
    if (next != _dragOffset) {
      setState(() => _dragOffset = next);
    }
  }

  void _onDragEnd(DragEndDetails details) {
    final velocity = details.primaryVelocity ?? 0.0;
    final shouldDismiss =
        _dragOffset >= LayoutConstants.deckPanelDismissDistance ||
            velocity >= LayoutConstants.deckPanelDismissVelocity;
    setState(() => _dragOffset = 0.0);
    if (shouldDismiss) {
      widget.onDismiss();
    }
  }

  void _onDragCancel() {
    if (_dragOffset != 0.0) {
      setState(() => _dragOffset = 0.0);
    }
  }

  @override
  Widget build(BuildContext context) {
    final dragProgress =
        _dragOffset / LayoutConstants.deckPanelDragFadeDistance;
    final opacity =
        1.0 - dragProgress * (1.0 - LayoutConstants.deckPanelDragMinOpacity);
    return GestureDetector(
      behavior: HitTestBehavior.translucent,
      // The drag is a touch convenience; assistive tech closes the panel via
      // its trigger button, so no scroll actions are added to the tree.
      excludeFromSemantics: true,
      onVerticalDragUpdate: _onDragUpdate,
      onVerticalDragEnd: _onDragEnd,
      onVerticalDragCancel: _onDragCancel,
      child: Transform.translate(
        offset: Offset(0.0, _dragOffset),
        child: Opacity(
          opacity: opacity.clamp(LayoutConstants.deckPanelDragMinOpacity, 1.0),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              _buildGrabber(),
              widget.child,
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildGrabber() {
    // The grabber is a visual hint plus a convenience tap target; the panel's
    // trigger button stays the accessible (48dp) toggle, so the semantics node
    // here announces the panel name and the swipe-down gesture.
    final title = widget.title;
    return Semantics(
      container: true,
      label: title == null
          ? StringConstants.deckPanelDismissHint
          : '$title${StringConstants.settingToastSeparator}'
              '${StringConstants.deckPanelDismissHint}',
      excludeSemantics: true,
      child: MouseRegion(
        cursor: SystemMouseCursors.resizeUpDown,
        child: GestureDetector(
          key: widget.grabberKey,
          behavior: HitTestBehavior.opaque,
          onTap: widget.onDismiss,
          child: ColoredBox(
            color: widget.surfaceColor,
            child: SizedBox(
              height: DeckPanelSheet.headerHeight(
                showGrabberPill: widget.showGrabberPill,
                hasTitle: title != null,
              ),
              child: widget.showGrabberPill
                  ? Center(
                      child: Container(
                        width: LayoutConstants.deckPanelGrabberWidth,
                        height: LayoutConstants.deckPanelGrabberThickness,
                        decoration: BoxDecoration(
                          color: FilmicColors.silverHalidePrimary.withValues(
                            alpha: LayoutConstants.deckPanelGrabberAlpha,
                          ),
                          borderRadius: BorderRadius.circular(
                            LayoutConstants.deckPanelGrabberThickness,
                          ),
                        ),
                      ),
                    )
                  : const SizedBox.expand(),
            ),
          ),
        ),
      ),
    );
  }
}
