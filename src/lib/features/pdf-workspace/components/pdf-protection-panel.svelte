<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import type { PdfProtectionPermissionsPreset } from '../services/pdf-commands';

	interface PermissionPresetOption {
		value: PdfProtectionPermissionsPreset;
		label: string;
		description: string;
	}

	interface Props {
		busy?: boolean;
		saveDisabled?: boolean;
		userPassword: string;
		confirmPassword: string;
		useCustomOwnerPassword: boolean;
		ownerPassword: string;
		permissionsPreset: PdfProtectionPermissionsPreset;
		errorMessage?: string;
		sourceSummary?: string;
		presetSummary?: string;
		sourceIsEncrypted?: boolean;
		onUserPasswordChange: (value: string) => void;
		onConfirmPasswordChange: (value: string) => void;
		onToggleCustomOwnerPassword: (value: boolean) => void;
		onOwnerPasswordChange: (value: string) => void;
		onPermissionsPresetChange: (value: PdfProtectionPermissionsPreset) => void;
		onCancel: () => void;
		onSave: () => void;
	}

	const PERMISSION_PRESETS: PermissionPresetOption[] = $derived([
		{
			value: 'read-only',
			label: $uiText("ui.copy.read_only" /* Read only */, "Read only"),
			description: $uiText("ui.copy.open_print_only" /* Open + print only */, "Open + print only")
		},
		{
			value: 'review',
			label: $uiText("ui.db1hub.review" /* Review */, "Review"),
			description: $uiText("ui.copy.print_copy_comment_fill" /* Print, copy, comment, fill */, "Print, copy, comment, fill")
		},
		{
			value: 'editable',
			label: $uiText("ui.copy.editable" /* Editable */, "Editable"),
			description: $uiText("ui.copy.all_common_permissions" /* All common permissions */, "All common permissions")
		}
	] as const);

	let {
		busy = false,
		saveDisabled = false,
		userPassword,
		confirmPassword,
		useCustomOwnerPassword,
		ownerPassword,
		permissionsPreset,
		errorMessage = '',
		sourceSummary = '',
		presetSummary = '',
		sourceIsEncrypted = false,
		onUserPasswordChange,
		onConfirmPasswordChange,
		onToggleCustomOwnerPassword,
		onOwnerPasswordChange,
		onPermissionsPresetChange,
		onCancel,
		onSave
	}: Props = $props();
</script>

<div class="border-b border-info/30 bg-info/10 px-3 py-3">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<div class="min-w-0 flex-1">
			<div class="text-sm font-semibold text-info-content">{$uiText("ui.pdf_workspace.protect_pdf_copy" /* Protect PDF copy */, "Protect PDF copy")}</div>
			<div class="text-xs opacity-70">{$uiText("ui.pdf_workspace.set_passwords_and_choose_what_the_saved_copy_should_al" /* Set passwords and choose what the saved copy should allow. */, "Set passwords and choose what the saved copy should allow.")}</div>
			{#if sourceSummary}
				<div class="mt-1 text-[11px] opacity-65">{sourceSummary}</div>
			{/if}
		</div>
		<div class="flex items-center gap-2">
			<button class="btn btn-xs btn-primary" onclick={onSave} disabled={busy || saveDisabled}>{$uiText("ui.pdf_workspace.save_protected_copy" /* Save protected copy */, "Save protected copy")}</button>
			<button class="btn btn-xs btn-ghost" onclick={onCancel} disabled={busy}>{$uiText("recent.cancel", "Cancel")}</button>
		</div>
	</div>

	{#if presetSummary || sourceIsEncrypted}
		<div class={`mt-3 rounded border px-3 py-2 text-[11px] ${sourceIsEncrypted ? 'border-warning/40 bg-warning/10 text-warning-content' : 'border-base-300/70 bg-base-100/70 opacity-80'}`}>
			{#if sourceIsEncrypted}
				<div class="font-medium">{$uiText("ui.pdf_workspace.this_source_pdf_is_already_encrypted" /* This source PDF is already encrypted. */, "This source PDF is already encrypted.")}</div>
				<div class="mt-1">{$uiText("ui.pdf_workspace.unlock_it_or_save_a_plain_copy_first_before_creating_a" /* Unlock it or save a plain copy first before creating a new protected copy. */, "Unlock it or save a plain copy first before creating a new protected copy.")}</div>
			{:else if presetSummary}
				{presetSummary}
			{/if}
		</div>
	{/if}

	<div class="mt-3 grid gap-3 lg:grid-cols-[minmax(0,1.2fr)_minmax(0,0.8fr)]">
		<div class="grid gap-3 sm:grid-cols-2">
			<label class="form-control gap-1">
				<span class="label-text text-xs font-medium">{$uiText("ui.pdf_workspace.open_password" /* Open password */, "Open password")}</span>
				<input
					class="input input-sm input-bordered"
					type="password"
					value={userPassword}
					oninput={(event) => onUserPasswordChange((event.currentTarget as HTMLInputElement).value)}
					placeholder={$uiText("ui.common.required", "Required")}
					disabled={busy}
				/>
			</label>

			<label class="form-control gap-1">
				<span class="label-text text-xs font-medium">{$uiText("ui.pdf_workspace.confirm_password" /* Confirm password */, "Confirm password")}</span>
				<input
					class="input input-sm input-bordered"
					type="password"
					value={confirmPassword}
					oninput={(event) => onConfirmPasswordChange((event.currentTarget as HTMLInputElement).value)}
					placeholder={$uiText("ui.pdf_workspace.repeat_password" /* Repeat password */, "Repeat password")}
					disabled={busy}
				/>
			</label>

			<div class="sm:col-span-2 flex flex-col gap-2">
				<label class="label cursor-pointer justify-start gap-2 px-0">
					<input
						class="checkbox checkbox-sm"
						type="checkbox"
						checked={useCustomOwnerPassword}
						onchange={(event) => onToggleCustomOwnerPassword((event.currentTarget as HTMLInputElement).checked)}
						disabled={busy}
					/>
					<span class="label-text text-xs">{$uiText("ui.pdf_workspace.use_custom_owner_password" /* Use custom owner password */, "Use custom owner password")}</span>
				</label>

				{#if useCustomOwnerPassword}
					<label class="form-control gap-1">
						<span class="label-text text-xs font-medium">{$uiText("ui.pdf_workspace.owner_password" /* Owner password */, "Owner password")}</span>
						<input
							class="input input-sm input-bordered"
							type="password"
							value={ownerPassword}
							oninput={(event) => onOwnerPasswordChange((event.currentTarget as HTMLInputElement).value)}
							placeholder={$uiText("ui.pdf_workspace.optional_but_recommended" /* Optional but recommended */, "Optional but recommended")}
							disabled={busy}
						/>
					</label>
				{:else}
					<div class="rounded border border-base-300/70 bg-base-100/70 px-3 py-2 text-[11px] opacity-70">
						{$uiText("ui.pdf_workspace.owner_password_will_be_auto_generated_for_the_saved_co" /* Owner password will be auto-generated for the saved copy. */, "Owner password will be auto-generated for the saved copy.")}
					</div>
				{/if}
			</div>
		</div>

		<div class="grid gap-2">
			<div class="text-xs font-medium uppercase tracking-wide opacity-70">{$uiText("ui.pdf_workspace.permission_preset" /* Permission preset */, "Permission preset")}</div>
			<div class="grid gap-2">
				{#each PERMISSION_PRESETS as preset}
					<button
						class={`rounded-lg border px-3 py-2 text-left transition-colors ${permissionsPreset === preset.value ? 'border-primary bg-primary/10' : 'border-base-300 bg-base-100'}`}
						onclick={() => onPermissionsPresetChange(preset.value)}
						disabled={busy}
					>
						<div class="text-sm font-medium">{preset.label}</div>
						<div class="text-[11px] opacity-70">{preset.description}</div>
					</button>
				{/each}
			</div>
		</div>
	</div>

	{#if errorMessage}
		<div class="mt-3 rounded border border-error/40 bg-error/10 px-3 py-2 text-xs text-error-content">
			{errorMessage}
		</div>
	{/if}
</div>