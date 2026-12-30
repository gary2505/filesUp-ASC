// 🔍 SEARCH: "measure subtool shared metadata" | "guide point tooltip source" - shared Tape Measure family labels/tooltips for toolbar + style popup parity.
// CRITICAL for next agent:
// 1) Keep this file as the single source of truth for Measure/Dimension/Guide labels + tooltips.
// 2) Style popup preset buttons must reuse these tooltips instead of hardcoded copy.
// 3) do-not-break rule: all entries stay under the same tape-measure controller family.

export type MeasureSubtoolId = 'measure' | 'dimension' | 'auto-dimensions' | 'guide-lines' | 'guide-point';

export type MeasureSubtoolEntry = {
	id: MeasureSubtoolId;
	label: string;
	labelKey: string;
	shortcut: string;
	tooltip: string;
	tooltipKey: string;
};

export const MEASURE_SUBTOOLS: MeasureSubtoolEntry[] = [
	{ id: 'measure', label: 'Measure', labelKey: "ui.copy.measure" /* Measure */, shortcut: 'T', tooltip: 'Measure distances between points with precise numeric input.', tooltipKey: "ui.copy.measure_distances_between_points_with_precise_numeric_input" /* Measure distances between points with precise numeric input. */ },
	{ id: 'dimension', label: 'Dimension', labelKey: "ui.copy.dimension" /* Dimension */, shortcut: 'D', tooltip: 'Dimension distance between two points. Shows live value and final result in the measurement readout.', tooltipKey: "ui.copy.dimension_distance_between_two_points_shows_live_value_and_final" /* Dimension distance between two points. Shows live value and final result in the measurement readout. */ },
	{ id: 'auto-dimensions', label: 'Auto Dimensions', labelKey: "ui.copy.auto_dimensions" /* Auto Dimensions */, shortcut: '—', tooltip: 'Click a room or closed shape to create outside dimensions and a centered inside size label.', tooltipKey: "ui.copy.click_a_room_or_closed_shape_to_create_outside_dimensions" /* Click a room or closed shape to create outside dimensions and a centered inside size label. */ },
	{ id: 'guide-lines', label: 'Guide Lines', labelKey: "ui.p3.guide_lines" /* Guide Lines */, shortcut: '—', tooltip: 'Create temporary dashed guide lines for alignment and snapping. Guides do not create geometry.', tooltipKey: "ui.copy.create_temporary_dashed_guide_lines_for_alignment_and_snapping_guides" /* Create temporary dashed guide lines for alignment and snapping. Guides do not create geometry. */ },
	{ id: 'guide-point', label: 'Guide Point', labelKey: "ui.copy.guide_point" /* Guide Point */, shortcut: '—', tooltip: 'Create a temporary guide point for inference and snapping. Useful for marking exact reference locations.', tooltipKey: "ui.copy.create_a_temporary_guide_point_for_inference_and_snapping_useful" /* Create a temporary guide point for inference and snapping. Useful for marking exact reference locations. */ }
];

export function getMeasureSubtool(id: MeasureSubtoolId): MeasureSubtoolEntry {
	return MEASURE_SUBTOOLS.find((entry) => entry.id === id) ?? MEASURE_SUBTOOLS[0];
}