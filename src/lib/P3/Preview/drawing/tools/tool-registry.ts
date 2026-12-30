/**
 * FILE: src/lib/P3/Preview/drawing/tool-registry.ts
 * USED BY: drawing-toolbar-v2.svelte, toolbar-tab-draw.svelte, toolbar-properties.svelte
 * PURPOSE: Metadata-driven tool registry — single source of truth for all drawing tool definitions.
 * TRIGGER: Imported at module load by toolbar components.
 * EVENT FLOW: Registry → toolbar renders tool buttons → user clicks → controller.setTool().
 * FUNCTIONS: getToolsForTab, getToolById
 * CRITICAL:
 * - Tool placement is data-driven so tabs can be reordered or tools moved between tabs.
 * - Each tool defines supported properties so the properties block can adapt.
 * - Only tools with a `controllerTool` value map to actual DrawingTool types in the controller.
 */

import type { DrawingTool } from '../drawing-model';

// 🔍 SEARCH: "tool registry types" - defines shape of each tool entry and supported property flags
export type ToolTabId = 'draw';
type ToolEntryTabId = ToolTabId | 'hidden';

export type ToolPropertyKey = 'size' | 'opacity' | 'color' | 'fill' | 'fontSize' | 'arrowHead' | 'style' | 'hardness' | 'flow' | 'angleSnap' | 'lengthSnap' | 'lineTolerance' | 'fillTolerance' | 'fillContiguous' | 'fillMode' | 'gradientOpts';

export interface ToolFlags {
	advanced?: boolean;
	experimental?: boolean;
	/** Tool maps to a live controller tool and can be activated */
	implemented?: boolean;
}

export interface ToolEntry {
	id: string;
	label: string;
	tab: ToolEntryTabId;
	tooltip: string;
	tooltipKey: string;
	shortcut?: string;
	/** Icon key — referenced in toolbar-tab-*.svelte for SVG rendering */
	icon: string;
	/** If set, clicking this tool calls controller.setTool(controllerTool) */
	controllerTool?: DrawingTool;
	/** Which property controls should appear when this tool is active */
	properties: ToolPropertyKey[];
	/** If set, clicking the tool runs a special action instead of setTool */
	action?: 'undo-redo' | 'clear' | 'toggleSnap' | 'toggleAngleLock' | 'toggleFillMode' | 'cycleStrokeMode' | 'cycleBrushHardness' | 'cycleBrushSpacing' | 'togglePrecisionSnap' | 'toggleLayerDraw' | 'toggleView3D';
	flags: ToolFlags;
}

// ── TAB 1 — DRAW ───────────────────────────────────────────────────
const DRAW_TOOLS: ToolEntry[] = [
	{
		id: 'select', label: 'Object Select', tab: 'draw',
		tooltip: 'Object Select (V). Select an edge or object. Double-click: whole line. Shift+click: add to selection. Triple-click: connected block.', tooltipKey: "ui.copy.object_select_v_select_an_edge_or_object_double_click" /* Object Select (V). Select an edge or object. Double-click: whole line. Shift+click: add to selection. Triple-click: connected block. */,
		shortcut: 'V', icon: 'select', controllerTool: 'select',
		properties: [], flags: { implemented: true }
	},
	{
		id: 'select-area', label: 'Select Area', tab: 'draw',
		tooltip: 'Select Area. Choose a temporary area-selection mode or Area Mask from the extension menu.', tooltipKey: "ui.copy.select_area_choose_a_temporary_area_selection_mode_or_area" /* Select Area. Choose a temporary area-selection mode or Area Mask from the extension menu. */,
		icon: 'select-area', controllerTool: 'select-area',
		properties: [], flags: { implemented: true }
	},
	{
		id: 'move', label: 'Move Objects', tab: 'draw',
		tooltip: 'Move Objects (M). Drag selected objects to reposition them.', tooltipKey: "ui.copy.move_objects_m_drag_selected_objects_to_reposition_them" /* Move Objects (M). Drag selected objects to reposition them. */,
		shortcut: 'M', icon: 'move', controllerTool: 'move',
		properties: [], flags: { implemented: true }
	},
	{
		id: 'move-selection', label: 'Move Selection', tab: 'draw',
		tooltip: 'Move Selection. Moves only the selected area border/mask, not objects.', tooltipKey: "ui.copy.move_selection_moves_only_the_selected_area_border_mask_not" /* Move Selection. Moves only the selected area border/mask, not objects. */,
		icon: 'move-selection', controllerTool: 'move',
		properties: [], flags: { implemented: true }
	},
	{
		id: 'view-3d-toggle', label: '3D On/Off', tab: 'draw',
		tooltip: '3D On/Off. Toggle 2D and 3D viewing/navigation mode.', tooltipKey: "ui.copy.3d_on_off_toggle_2d_and_3d_viewing_navigation_mode" /* 3D On/Off. Toggle 2D and 3D viewing/navigation mode. */,
		icon: 'view-3d-toggle', action: 'toggleView3D',
		properties: [], flags: { implemented: true }
	},
	{
		id: 'brush', label: 'Brush', tab: 'draw',
		tooltip: 'Brush (B). Draw, paint, and recolor. Shift+B cycles Brush, Pencil, Marker, and Color Replacement.', tooltipKey: "ui.copy.brush_b_draw_paint_and_recolor_shift_b_cycles_brush" /* Brush (B). Draw, paint, and recolor. Shift+B cycles Brush, Pencil, Marker, and Color Replacement. */,
		shortcut: 'B', icon: 'brush', controllerTool: 'brush',
		properties: ['size', 'hardness', 'opacity', 'color'], flags: { implemented: true }
	},
	{
		id: 'retouch', label: 'Retouch', tab: 'draw',
		tooltip: 'Retouch (J). Fix, replace, restore, soften, sharpen, and tone image areas. Shift+J cycles healing tools. S = Clone. R = Blur/Sharpen/Smudge. O = Dodge/Burn/Sponge.', tooltipKey: "ui.copy.retouch_j_fix_replace_restore_soften_sharpen_and_tone_image" /* Retouch (J). Fix, replace, restore, soften, sharpen, and tone image areas. Shift+J cycles healing tools. S = Clone. R = Blur/Sharpen/Smudge. O = Dodge/Burn/Sponge. */,
		shortcut: 'J', icon: 'retouch',
		properties: ['size', 'hardness', 'opacity', 'flow'], flags: { implemented: true }
	},
	{
		id: 'eraser', label: 'Eraser', tab: 'draw',
		tooltip: 'Smart Eraser (E). Click an object to remove it. Drag on background pixels to erase. Hold Alt to force Object. Hold Shift to force Background. Shift+E = Segment Eraser. Shift+Alt+E = Point Eraser.', tooltipKey: "ui.copy.smart_eraser_e_click_an_object_to_remove_it_drag" /* Smart Eraser (E). Click an object to remove it. Drag on background pixels to erase. Hold Alt to force Object. Hold Shift to force Background. Shift+E = Segment Eraser. Shift+Alt+E = Point Eraser. */,
		shortcut: 'E', icon: 'eraser', controllerTool: 'eraser',
		properties: ['size', 'hardness', 'opacity'], flags: { implemented: true }
	},
	{
		id: 'pen', label: 'Pen', tab: 'draw',
		tooltip: 'Pen (P). Draw smooth freehand curves (Catmull-Rom spline).', tooltipKey: "ui.copy.pen_p_draw_smooth_freehand_curves_catmull_rom_spline" /* Pen (P). Draw smooth freehand curves (Catmull-Rom spline). */,
		shortcut: 'P', icon: 'pen', controllerTool: 'pen',
		properties: ['size', 'hardness', 'opacity', 'color'], flags: { implemented: true }
	},
	{
		id: 'text', label: 'Text', tab: 'draw',
		tooltip: 'Text (Alt+T). Add text labels or notes.', tooltipKey: "ui.copy.text_alt_t_add_text_labels_or_notes" /* Text (Alt+T). Add text labels or notes. */,
		shortcut: 'Alt+T', icon: 'text', controllerTool: 'text',
		properties: ['fontSize', 'opacity', 'color'], flags: { implemented: true }
	},
	{
		id: 'tape-measure', label: 'Tape Measure', tab: 'draw',
		tooltip: 'Tape Measure (T). Measure distance between two points. Right-click or press-hold for Guide Lines and Guide Point.', tooltipKey: "ui.copy.tape_measure_t_measure_distance_between_two_points_right_click" /* Tape Measure (T). Measure distance between two points. Right-click or press-hold for Guide Lines and Guide Point. */,
		shortcut: 'T', icon: 'tape-measure', controllerTool: 'tape-measure',
		properties: ['size', 'opacity', 'color', 'style'], flags: { implemented: true }
	},
	{
		id: 'line', label: 'Line', tab: 'draw',
		tooltip: 'Line (L). Click: draw line. Double-click: select object piece. Triple-click: select larger part. Hold Shift to constrain angle. Right-click or ▸ for line style.', tooltipKey: "ui.copy.line_l_click_draw_line_double_click_select_object_piece" /* Line (L). Click: draw line. Double-click: select object piece. Triple-click: select larger part. Hold Shift to constrain angle. Right-click or ▸ for line style. */,
		shortcut: 'L', icon: 'line', controllerTool: 'line',
		properties: ['size', 'opacity', 'color', 'angleSnap', 'lengthSnap', 'lineTolerance'], flags: { implemented: true }
	},
	{
		id: 'offset', label: 'Create Parallel Line', tab: 'draw',
		tooltip: 'Create Parallel Line (F). Click a source line-like object, then drag to set offset distance.', tooltipKey: "ui.copy.create_parallel_line_f_click_a_source_line_like_object" /* Create Parallel Line (F). Click a source line-like object, then drag to set offset distance. */,
		shortcut: 'F', icon: 'offset', controllerTool: 'offset',
		properties: [], flags: { implemented: true }
	},
	{
		id: 'arrow', label: 'Arrow', tab: 'draw',
		tooltip: 'Arrow (A). Draw a line with an arrowhead. Hold Shift to constrain the angle.', tooltipKey: "ui.copy.arrow_a_draw_a_line_with_an_arrowhead_hold_shift" /* Arrow (A). Draw a line with an arrowhead. Hold Shift to constrain the angle. */,
		shortcut: 'A', icon: 'arrow', controllerTool: 'arrow',
		properties: ['size', 'opacity', 'color', 'arrowHead', 'angleSnap', 'lengthSnap'], flags: { implemented: true }
	},
	{
		id: 'rect', label: 'Rectangle', tab: 'draw',
		tooltip: 'Rectangle (R). Draw a rectangle. Shift = square. Alt = draw from center. Shift+Alt = square from center. Alt-click edge to cut and continue.', tooltipKey: "ui.copy.rectangle_r_draw_a_rectangle_shift_square_alt_draw_from" /* Rectangle (R). Draw a rectangle. Shift = square. Alt = draw from center. Shift+Alt = square from center. Alt-click edge to cut and continue. */,
		shortcut: 'R', icon: 'rect', controllerTool: 'rect',
		properties: ['size', 'opacity', 'color', 'fill'], flags: { implemented: true }
	},
	{
		id: 'fill-bucket', label: 'Fill', tab: 'draw',
		tooltip: 'Fill (Shift+F). Bucket: click a shape to fill it. Gradient: drag to paint a gradient. Smart Fill: context-aware region fill. Right-click or ▸ to switch mode.', tooltipKey: "ui.copy.fill_shift_f_bucket_click_a_shape_to_fill_it" /* Fill (Shift+F). Bucket: click a shape to fill it. Gradient: drag to paint a gradient. Smart Fill: context-aware region fill. Right-click or ▸ to switch mode. */,
		shortcut: 'Shift+F', icon: 'fill-bucket', controllerTool: 'fill-bucket',
		properties: ['fillMode', 'opacity', 'gradientOpts', 'fillTolerance', 'fillContiguous', 'color'], flags: { implemented: true }
	},
	{
		id: 'picker', label: 'Color Picker', tab: 'draw',
		tooltip: 'Color Picker (I). Click to pick a color from the image or drawing.', tooltipKey: "ui.copy.color_picker_i_click_to_pick_a_color_from_the" /* Color Picker (I). Click to pick a color from the image or drawing. */,
		shortcut: 'I', icon: 'picker', controllerTool: 'picker',
		properties: [], flags: { implemented: true }
	},
	{
		id: 'undo-redo', label: 'Undo / Redo', tab: 'draw',
		tooltip: 'Undo (Ctrl+Z) / Redo (Ctrl+Shift+Z)', tooltipKey: "ui.copy.undo_ctrl_z_redo_ctrl_shift_z" /* Undo (Ctrl+Z) / Redo (Ctrl+Shift+Z) */,
		shortcut: 'Ctrl+Z', icon: 'undo-redo', action: 'undo-redo',
		properties: [], flags: { implemented: true }
	},
	{
		id: 'straighten', label: 'Straighten', tab: 'draw',
		tooltip: 'Straighten (Shift+S). Drag to rotate the drawing overlay to a new angle.', tooltipKey: "ui.copy.straighten_shift_s_drag_to_rotate_the_drawing_overlay_to" /* Straighten (Shift+S). Drag to rotate the drawing overlay to a new angle. */,
		icon: 'straighten', controllerTool: 'straighten',
		properties: [], flags: { implemented: true }
	},
	{
		id: 'favorites', label: 'Favorites', tab: 'draw',
		tooltip: 'Favorites (★). Show your starred tool presets in the Style popup.', tooltipKey: "ui.copy.favorites_show_your_starred_tool_presets_in_the_style_popup" /* Favorites (★). Show your starred tool presets in the Style popup. */,
		icon: 'favorites', action: 'toggleFillMode',
		properties: [], flags: { implemented: true }
	},
];

const HIDDEN_TOOLS: ToolEntry[] = [
	{ id: 'bezier', label: 'Bezier Curve', tab: 'hidden', tooltip: 'Bezier Curve (C). Drag to draw a smooth cubic Bezier arc. Use Node Edit (N) to adjust control handles.', tooltipKey: "ui.copy.bezier_curve_c_drag_to_draw_a_smooth_cubic_bezier" /* Bezier Curve (C). Drag to draw a smooth cubic Bezier arc. Use Node Edit (N) to adjust control handles. */, shortcut: 'C', icon: 'bezier', controllerTool: 'bezier', properties: ['size', 'opacity', 'color'], flags: { advanced: true, implemented: true } },
	{ id: 'node-edit', label: 'Node Edit', tab: 'hidden', tooltip: 'Node Edit (N). Select a Bezier curve, then drag its anchor or control-point handles to reshape it.', tooltipKey: "ui.copy.node_edit_n_select_a_bezier_curve_then_drag_its" /* Node Edit (N). Select a Bezier curve, then drag its anchor or control-point handles to reshape it. */, shortcut: 'N', icon: 'node-edit', controllerTool: 'node-edit', properties: [], flags: { advanced: true, implemented: true } },
	{ id: 'dashed-line', label: 'Dashed Line', tab: 'hidden', tooltip: 'Dashed Line. Draw a dashed or dotted line.', tooltipKey: "ui.copy.dashed_line_draw_a_dashed_or_dotted_line" /* Dashed Line. Draw a dashed or dotted line. */, icon: 'dashed-line', controllerTool: 'dashed-line', properties: ['size', 'opacity', 'color', 'style'], flags: { advanced: true, implemented: true } },
	{ id: 'arrowheads', label: 'Arrowheads / End Caps', tab: 'hidden', tooltip: 'Double Arrow. Draw an arrow with arrowheads at both ends.', tooltipKey: "ui.copy.double_arrow_draw_an_arrow_with_arrowheads_at_both_ends" /* Double Arrow. Draw an arrow with arrowheads at both ends. */, icon: 'arrowheads', controllerTool: 'double-arrow', properties: ['size', 'opacity', 'color'], flags: { advanced: true, implemented: true } },
	{ id: 'rotated-rect', label: 'Rotated Rectangle', tab: 'hidden', tooltip: 'Rotated Rect. Draws at the current overlay rotation. Angle Snap rounds that rotation to the nearest configured step before drawing.', tooltipKey: "ui.copy.rotated_rect_draws_at_the_current_overlay_rotation_angle_snap" /* Rotated Rect. Draws at the current overlay rotation. Angle Snap rounds that rotation to the nearest configured step before drawing. */, icon: 'rotated-rect', controllerTool: 'rotated-rect', properties: ['size', 'opacity', 'color', 'fill', 'angleSnap'], flags: { advanced: true, implemented: true } },
	{ id: 'polygon', label: 'Polygon', tab: 'hidden', tooltip: 'Polygon. Draw a regular polygon. Drag from center to set size.', tooltipKey: "ui.copy.polygon_draw_a_regular_polygon_drag_from_center_to_set" /* Polygon. Draw a regular polygon. Drag from center to set size. */, icon: 'polygon', controllerTool: 'polygon', properties: ['size', 'opacity', 'color', 'fill'], flags: { advanced: true, implemented: true } },
	{ id: 'arc', label: 'Arc', tab: 'hidden', tooltip: 'Arc. Draw a curved arc. Drag from center to set size.', tooltipKey: "ui.copy.arc_draw_a_curved_arc_drag_from_center_to_set" /* Arc. Draw a curved arc. Drag from center to set size. */, icon: 'arc', controllerTool: 'arc', properties: ['size', 'opacity', 'color'], flags: { advanced: true, implemented: true } },
	{ id: 'pie', label: 'Pie', tab: 'hidden', tooltip: 'Pie. Draw a pie wedge. Drag from center — angle follows the drag direction.', tooltipKey: "ui.copy.pie_draw_a_pie_wedge_drag_from_center_angle_follows" /* Pie. Draw a pie wedge. Drag from center — angle follows the drag direction. */, icon: 'pie', controllerTool: 'pie', properties: ['size', 'opacity', 'color', 'fill'], flags: { advanced: true, implemented: true } },
	{ id: 'lasso', label: 'Select Shapes (Lasso)', tab: 'hidden', tooltip: 'Select Shapes (Q). Draw a freehand selection shape to select objects inside it.', tooltipKey: "ui.copy.select_shapes_q_draw_a_freehand_selection_shape_to_select" /* Select Shapes (Q). Draw a freehand selection shape to select objects inside it. */, shortcut: 'Q', icon: 'lasso', controllerTool: 'lasso', properties: [], flags: { advanced: true, implemented: true } },
	{ id: 'ruler', label: 'Ruler', tab: 'hidden', tooltip: 'Ruler (U). Draw a dimension-annotation line with endpoint ticks and a pixel distance label.', tooltipKey: "ui.copy.ruler_u_draw_a_dimension_annotation_line_with_endpoint_ticks" /* Ruler (U). Draw a dimension-annotation line with endpoint ticks and a pixel distance label. */, shortcut: 'U', icon: 'ruler', controllerTool: 'ruler', properties: ['size', 'opacity', 'color'], flags: { advanced: true, implemented: true } },
	{ id: 'fill-mode', label: 'Fill Mode', tab: 'hidden', tooltip: 'Fill Mode (Alt+F). Toggle fill on/off for the active tool and all selected shapes.', tooltipKey: "ui.copy.fill_mode_alt_f_toggle_fill_on_off_for_the" /* Fill Mode (Alt+F). Toggle fill on/off for the active tool and all selected shapes. */, shortcut: 'Alt+F', icon: 'fill-mode', action: 'toggleFillMode', properties: [], flags: { advanced: true, implemented: true } },
	{ id: 'stroke-mode', label: 'Stroke Alignment', tab: 'hidden', tooltip: 'Stroke Alignment (Shift+Q). Quick-cycle selected closed shapes between center, inside, and outside. The primary control lives in the Style popup.', tooltipKey: "ui.copy.stroke_alignment_shift_q_quick_cycle_selected_closed_shapes_between" /* Stroke Alignment (Shift+Q). Quick-cycle selected closed shapes between center, inside, and outside. The primary control lives in the Style popup. */, shortcut: 'Shift+Q', icon: 'stroke-mode', action: 'cycleStrokeMode', properties: [], flags: { advanced: true, implemented: true } },
	{ id: 'brush-hardness', label: 'Brush Hardness', tab: 'hidden', tooltip: 'Brush Hardness (H). Cycle brush edge hardness: hard → 75% → 35%.', tooltipKey: "ui.copy.brush_hardness_h_cycle_brush_edge_hardness_hard_75_35" /* Brush Hardness (H). Cycle brush edge hardness: hard → 75% → 35%. */, shortcut: 'H', icon: 'brush-hardness', action: 'cycleBrushHardness', properties: [], flags: { advanced: true, implemented: true } },
	{ id: 'brush-spacing', label: 'Brush Spacing', tab: 'hidden', tooltip: 'Brush Spacing (Shift+H). Cycle brush mark spacing: tight → medium → wide.', tooltipKey: "ui.copy.brush_spacing_shift_h_cycle_brush_mark_spacing_tight_medium" /* Brush Spacing (Shift+H). Cycle brush mark spacing: tight → medium → wide. */, shortcut: 'Shift+H', icon: 'brush-spacing', action: 'cycleBrushSpacing', properties: [], flags: { advanced: true, implemented: true } },
	{ id: 'angle-lock', label: 'Angle Lock', tab: 'hidden', tooltip: 'Angle Lock (Alt+A). Lock lines to horizontal or vertical only.', tooltipKey: "ui.copy.angle_lock_alt_a_lock_lines_to_horizontal_or_vertical" /* Angle Lock (Alt+A). Lock lines to horizontal or vertical only. */, shortcut: 'Alt+A', icon: 'angle-lock', action: 'toggleAngleLock', properties: [], flags: { advanced: true, implemented: true } },
	{ id: 'workspace-snap', label: 'Workspace Snap', tab: 'hidden', tooltip: 'Workspace Snap (S). Global snap assist for drawing interactions across tools.', tooltipKey: "ui.copy.workspace_snap_s_global_snap_assist_for_drawing_interactions_across" /* Workspace Snap (S). Global snap assist for drawing interactions across tools. */, shortcut: 'S', icon: 'snap', action: 'toggleSnap', properties: [], flags: { advanced: true, implemented: true } },
	{ id: 'precision-snap', label: 'Precision Snap', tab: 'hidden', tooltip: 'Precision Snap (Alt+S). Snap drawing to nearby item endpoints, centers, and edges — or to the 1% grid when nothing is nearby.', tooltipKey: "ui.copy.precision_snap_alt_s_snap_drawing_to_nearby_item_endpoints" /* Precision Snap (Alt+S). Snap drawing to nearby item endpoints, centers, and edges — or to the 1% grid when nothing is nearby. */, shortcut: 'Alt+S', icon: 'precision-snap', action: 'togglePrecisionSnap', properties: [], flags: { advanced: true, implemented: true } },
	{ id: 'layer-draw', label: 'Layer-Aware Drawing', tab: 'hidden', tooltip: 'Layer Draw (Shift+K). Toggle layer-aware drawing mode — annotations respect layer structure.', tooltipKey: "ui.copy.layer_draw_shift_k_toggle_layer_aware_drawing_mode_annotations" /* Layer Draw (Shift+K). Toggle layer-aware drawing mode — annotations respect layer structure. */, shortcut: 'Shift+K', icon: 'layer-draw', action: 'toggleLayerDraw', properties: [], flags: { advanced: true, implemented: true } },
	{ id: 'vector-annotations', label: 'Vector Annotations', tab: 'hidden', tooltip: 'Vector Annotations (Shift+T). Place a text label with a visible background box — great for callouts and notes.', tooltipKey: "ui.copy.vector_annotations_shift_t_place_a_text_label_with_a" /* Vector Annotations (Shift+T). Place a text label with a visible background box — great for callouts and notes. */, shortcut: 'Shift+T', icon: 'vector-annotations', controllerTool: 'vector-annotations', properties: ['fontSize', 'opacity', 'color'], flags: { advanced: true, implemented: true } },
	{
		id: 'selection-mask',
		label: 'Area Mask',
		tab: 'hidden',
		tooltip: 'Area Mask. Draw a persistent freehand mask region for export-time masking.', tooltipKey: "ui.copy.area_mask_draw_a_persistent_freehand_mask_region_for_export" /* Area Mask. Draw a persistent freehand mask region for export-time masking. */,
		icon: 'selection-mask',
		controllerTool: 'selection-mask',
		properties: [],
		flags: { advanced: true, implemented: true }
	}
];

// 🔍 SEARCH: "tool registry all tools" - combined registry of all tools
const ALL_TOOLS: ToolEntry[] = [...DRAW_TOOLS, ...HIDDEN_TOOLS];

export function getToolsForTab(tabId: ToolTabId): ToolEntry[] {
	return ALL_TOOLS.filter((t) => t.tab === tabId);
}

export function getToolById(id: string): ToolEntry | undefined {
	return ALL_TOOLS.find((t) => t.id === id);
}

export { ALL_TOOLS, DRAW_TOOLS };
