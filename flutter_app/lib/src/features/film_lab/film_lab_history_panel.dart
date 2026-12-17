import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/edit_history_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';

export 'film_lab_history_icons.dart';

/// Interactive Undo/Redo Edit History stack panel for `FilmLabWorkspace`.
///
/// Omits any duplicate `'History'` header text because `FilmLabHeaderBar`
/// already displays the active history sheet title, exposing only a concise
/// tabular step position and a 44×44dp borderless [ClosePanelVectorIcon].
class FilmLabHistoryPanel extends StatefulWidget {
  const FilmLabHistoryPanel({
    required this.history,
    required this.onUndo,
    required this.onRedo,
    required this.onSelectIndex,
    required this.onClose,
    super.key,
  });

  static const String closeHistoryTooltip = 'Close history';
  static const String _stepCountSeparator = ' / ';
  static const String _stepIndexPrefix = '#';

  final EditHistoryState history;
  final VoidCallback onUndo;
  final VoidCallback onRedo;
  final ValueChanged<int> onSelectIndex;
  final VoidCallback onClose;

  @override
  State<FilmLabHistoryPanel> createState() => _FilmLabHistoryPanelState();
}

class _FilmLabHistoryPanelState extends State<FilmLabHistoryPanel> {
  final ScrollController _scrollController = ScrollController();

  @override
  void initState() {
    super.initState();
    _scheduleScrollToActive();
  }

  @override
  void didUpdateWidget(covariant FilmLabHistoryPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.history.currentIndex != widget.history.currentIndex ||
        oldWidget.history.entries.length != widget.history.entries.length) {
      _scheduleScrollToActive();
    }
  }

  @override
  void dispose() {
    _scrollController.dispose();
    super.dispose();
  }

  void _scheduleScrollToActive() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !_scrollController.hasClients) {
        return;
      }
      final pos = _scrollController.position;
      if (!pos.hasContentDimensions || pos.maxScrollExtent <= 0.0) {
        return;
      }
      final idx = widget.history.currentIndex;
      const rowExtent =
          LayoutConstants.minTouchTargetSize + LayoutConstants.space2;
      final itemCenter =
          LayoutConstants.space6 + idx * rowExtent + rowExtent * 0.5;
      final target = (itemCenter - pos.viewportDimension * 0.5)
          .clamp(0.0, pos.maxScrollExtent);
      _scrollController.jumpTo(target);
    });
  }

  @override
  Widget build(BuildContext context) {
    final entries = widget.history.entries;
    final currentIndex = widget.history.currentIndex;

    return Container(
      key: FilmicFilmLabKeys.filmLabHistoryPanel,
      color: Colors.transparent,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _buildToolbarRow(entries.length, currentIndex),
          const Divider(height: LayoutConstants.fineHairlineThickness),
          ConstrainedBox(
            constraints: const BoxConstraints(
              maxHeight: LayoutConstants.editHistoryPanelMaxHeight,
            ),
            child: VerticalEdgeFadeMask(
              child: _HistoryStepList(
                scrollController: _scrollController,
                entries: entries,
                currentIndex: currentIndex,
                onSelectIndex: widget.onSelectIndex,
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildToolbarRow(int totalCount, int currentIndex) {
    final stepSummary = totalCount > 0
        ? '${currentIndex + 1}${FilmLabHistoryPanel._stepCountSeparator}$totalCount'
        : '';
    return Padding(
      padding: const EdgeInsets.only(
        left: LayoutConstants.space12,
        right: LayoutConstants.space4,
      ),
      child: Row(
        children: <Widget>[
          Expanded(
            child: stepSummary.isEmpty
                ? const SizedBox.shrink()
                : Text(
                    stepSummary,
                    maxLines: 1,
                    softWrap: false,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: FilmicColors.seleniumSecondary,
                      fontWeight: FontWeight.w600,
                      fontFeatures: const <FontFeature>[
                        FontFeature.tabularFigures(),
                      ],
                    ),
                  ),
          ),
          Semantics(
            button: true,
            label: FilmLabHistoryPanel.closeHistoryTooltip,
            child: Tooltip(
              message: FilmLabHistoryPanel.closeHistoryTooltip,
              excludeFromSemantics: true,
              preferBelow: false,
              child: InkWell(
                key: FilmicFilmLabKeys.closeFilmLabHistoryButton,
                canRequestFocus: false,
                customBorder: const CircleBorder(),
                onTap: widget.onClose,
                child: const SizedBox.square(
                  dimension: LayoutConstants.minTouchTargetSize,
                  child: Center(
                    child: ClosePanelVectorIcon(
                      size: LayoutConstants.inlineIconSize,
                      color: FilmicColors.seleniumSecondary,
                    ),
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _HistoryStepList extends StatelessWidget {
  const _HistoryStepList({
    required this.scrollController,
    required this.entries,
    required this.currentIndex,
    required this.onSelectIndex,
  });

  static const double _undoneRowOpacity = 0.50;
  static const double _dotDiameter = 6.0;
  static const double _stepNumberWidth = 26.0;

  final ScrollController scrollController;
  final List<EditHistoryEntry> entries;
  final int currentIndex;
  final ValueChanged<int> onSelectIndex;

  @override
  Widget build(BuildContext context) {
    return ListView.separated(
      controller: scrollController,
      primary: false,
      shrinkWrap: true,
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space6,
      ),
      itemCount: entries.length,
      separatorBuilder: (_, __) =>
          const SizedBox(height: LayoutConstants.space2),
      itemBuilder: (context, index) {
        final entry = entries[index];
        final isCurrent = index == currentIndex;
        final isUndoneFuture = index > currentIndex;
        return _buildHistoryRow(
          index: index,
          entry: entry,
          isCurrent: isCurrent,
          isUndoneFuture: isUndoneFuture,
        );
      },
    );
  }

  Widget _buildHistoryDot({
    required bool isCurrent,
    required bool isUndoneFuture,
  }) {
    return Container(
      width: _dotDiameter,
      height: _dotDiameter,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: isCurrent
            ? FilmicColors.brassDialAccent
            : (isUndoneFuture
                ? FilmicColors.engravingMuted
                : FilmicColors.seleniumSecondary),
      ),
    );
  }

  Widget _buildHistoryStepIndex(int index, {required bool isCurrent}) {
    return SizedBox(
      width: _stepNumberWidth,
      child: Text(
        '${FilmLabHistoryPanel._stepIndexPrefix}${index + 1}',
        style: FilmicTheme.microEngravedStyle.copyWith(
          color: isCurrent
              ? FilmicColors.silverHalidePrimary
              : FilmicColors.seleniumSecondary,
          fontWeight: isCurrent ? FontWeight.w700 : FontWeight.w500,
          fontFeatures: const <FontFeature>[
            FontFeature.tabularFigures(),
          ],
        ),
      ),
    );
  }

  Widget _buildHistoryRow({
    required int index,
    required EditHistoryEntry entry,
    required bool isCurrent,
    required bool isUndoneFuture,
  }) {
    return InkWell(
      key: FilmicFilmLabKeys.filmLabHistoryItem(index),
      borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
      onTap: () => onSelectIndex(index),
      child: Container(
        constraints: const BoxConstraints(
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space10,
          vertical: LayoutConstants.space6,
        ),
        decoration: BoxDecoration(
          color: isCurrent
              ? FilmicColors.silverHalidePrimary.withValues(
                  alpha: LayoutConstants.historyPanelActiveRowFillAlpha,
                )
              : Colors.transparent,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
        ),
        child: Opacity(
          opacity: isUndoneFuture ? _undoneRowOpacity : 1.0,
          child: Row(
            children: <Widget>[
              _buildHistoryDot(
                isCurrent: isCurrent,
                isUndoneFuture: isUndoneFuture,
              ),
              const SizedBox(width: LayoutConstants.space8),
              _buildHistoryStepIndex(index, isCurrent: isCurrent),
              Expanded(
                child: Text(
                  entry.label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: isCurrent
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                    fontWeight: isCurrent ? FontWeight.w600 : FontWeight.w400,
                  ),
                ),
              ),
              _buildHistoryRowStatusLabel(
                isCurrent: isCurrent,
                isUndoneFuture: isUndoneFuture,
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildHistoryRowStatusLabel({
    required bool isCurrent,
    required bool isUndoneFuture,
  }) {
    if (isCurrent) {
      return Text(
        FilmicFilmLabStrings.editHistoryCurrentBadge,
        style: FilmicTheme.microEngravedStyle.copyWith(
          color: FilmicColors.brassDialAccent,
          fontWeight: FontWeight.w700,
        ),
      );
    }
    if (isUndoneFuture) {
      return Text(
        FilmicFilmLabStrings.editHistoryRedoAdaptiveLabel,
        style: FilmicTheme.microEngravedStyle.copyWith(
          color: FilmicColors.seleniumSecondary,
        ),
      );
    }
    return const SizedBox.shrink();
  }
}
