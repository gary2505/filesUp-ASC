<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
</script>

<p class="m-3 place-self-center rounded-lg bg-error px-3 py-2 text-center text-sm font-medium text-error-content" role="alert">
	{$uiText('ui.p3.unable_to_load_image', "This image can't be displayed because it appears to be corrupted.")}
</p>
