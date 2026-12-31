<script lang="ts">
  import * as AlertDialog from './ui/alert-dialog/index.js';

  /**
   * Standard unsaved-changes confirm used when a form dialog is
   * dismissed while dirty. `onconfirm` closes the owning dialog.
   */
  let {
    open = $bindable(false),
    onconfirm,
    title = 'Discard changes?',
    description = 'You have unsaved changes. Discard them and close?',
  }: {
    open?: boolean;
    onconfirm: () => void;
    title?: string;
    description?: string;
  } = $props();
</script>

<AlertDialog.Root bind:open>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="bg-black/50" />
    <AlertDialog.Content class="w-[min(92vw,440px)] bg-card text-card-foreground p-5 gap-0 data-[size=default]:max-w-[440px] data-[size=default]:sm:max-w-[440px]">
      <AlertDialog.Header class="text-left place-items-start">
        <AlertDialog.Title class="text-lg font-semibold">{title}</AlertDialog.Title>
        <AlertDialog.Description>{description}</AlertDialog.Description>
      </AlertDialog.Header>
      <AlertDialog.Footer class="mx-0 mb-0 mt-5 border-t-0 bg-transparent p-0 rounded-none flex-row justify-end">
        <AlertDialog.Cancel>Keep editing</AlertDialog.Cancel>
        <AlertDialog.Action
          variant="destructive"
          onclick={() => {
            open = false;
            onconfirm();
          }}>Discard changes</AlertDialog.Action
        >
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
