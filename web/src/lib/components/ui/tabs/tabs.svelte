<script lang="ts">
	import { Tabs as TabsPrimitive } from "bits-ui";
	import { cn } from "$lib/utils.js";

	// Local patch: upstream classes target bits-ui v3 attributes
	// (data-horizontal/data-active); this project is on bits-ui v2, which
	// emits data-orientation/data-state. Variants in tabs*.svelte use those.
	// The same applies to data-[state=open/closed] in dialog/select/popover.

	let {
		ref = $bindable(null),
		value = $bindable(""),
		class: className,
		...restProps
	}: TabsPrimitive.RootProps = $props();
</script>

<TabsPrimitive.Root
	bind:ref
	bind:value
	data-slot="tabs"
	class={cn("gap-2 group/tabs flex data-[orientation=horizontal]:flex-col", className)}
	{...restProps}
/>
