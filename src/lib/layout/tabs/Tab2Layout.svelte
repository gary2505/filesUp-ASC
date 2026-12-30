<script lang="ts">
	import FileViewPanel from '$lib/features/panels/FileViewPanel.svelte';
	import ToolBar from '$lib/features/toolsbar/tool-bar.svelte';
	import Resizer from '$lib/features/resizer/resizer.svelte';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';

	// Create logger for this component
	const log = createDebugLogger('Tab2Layout');
	const SCOPE = 'ui' as const;

	log.debug(SCOPE, 'init', 'Files Tab 2 (Commander/Transfer) layout loading');
</script>

<div class="tab2-layout h-full flex flex-col">
	<!-- Main content with resizable panels -->
	<div class="main-container flex-1 flex overflow-hidden">
		<!-- Left Pane (Commander style) -->
		<div class="left-pane flex-1">
			<FileViewPanel viewType="commander-left" />
		</div>

		<Resizer direction="vertical" />

		<!-- Right Pane (Commander style) -->
		<div class="right-pane flex-1">
			<FileViewPanel viewType="commander-right" />
		</div>

		<Resizer direction="vertical" />

		<!-- Right ToolBar -->
		<div class="toolbar-container">
			<ToolBar tabType="transfer" />
		</div>
	</div>
</div>

<style>
	.toolbar-container {
		width: 60px;
		min-width: 50px;
		max-width: 120px;
	}
</style>
