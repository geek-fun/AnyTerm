import { cva, type VariantProps } from 'class-variance-authority';

export { default as Badge } from './Badge.vue';

export const badgeVariants = cva(
  'inline-flex items-center gap-1 rounded-md border px-1.5 py-0.5 text-[11px] font-medium leading-tight whitespace-nowrap',
  {
    variants: {
      variant: {
        outline: 'border-border bg-transparent text-muted-foreground',
        secondary: 'border-transparent bg-secondary text-secondary-foreground',
        accent: 'border-transparent bg-selection text-primary-text',
        success: 'border-border bg-surface text-[hsl(var(--status-success))]',
        warning: 'border-border bg-surface text-[hsl(var(--status-warning))]',
        destructive: 'border-border bg-surface text-destructive-text',
      },
    },
    defaultVariants: {
      variant: 'outline',
    },
  },
);

export type BadgeVariants = VariantProps<typeof badgeVariants>;
