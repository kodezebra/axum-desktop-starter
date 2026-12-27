export { cn } from "cn";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type WithoutChild<T> = T extends { child?: any } ? Omit<T, "child"> : T;
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type WithoutChildren<T> = T extends { children?: any } ? Omit<T, "children"> : T;
export type WithoutChildrenOrChild<T> = WithoutChildren<WithoutChild<T>>;
export type WithElementRef<T, U extends HTMLElement = HTMLElement> = T & { ref?: U | null };

/** Dialog onOpenAutoFocus: land on the first field, not the Close button. */
export function focusFirstField(event: Event) {
	const root =
		((event.currentTarget ?? event.target) as HTMLElement | null)?.closest?.('[role="dialog"]') ??
		document.querySelector('[role="dialog"]');
	const field = root?.querySelector<HTMLElement>('input:not([type="hidden"]), textarea, select');
	if (field) {
		event.preventDefault();
		field.focus();
	}
}
