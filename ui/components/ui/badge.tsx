import * as React from "react";
import { cn } from "@/lib/utils";

export interface BadgeProps extends React.HTMLAttributes<HTMLSpanElement> {
  variant?: "default" | "secondary" | "destructive" | "outline" | "success" | "warning";
}

export function Badge({ className, variant = "secondary", ...props }: BadgeProps) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[11px] font-semibold",
        variant === "default" && "accent-gradient text-white",
        variant === "secondary" &&
          "bg-[var(--bg-elevated)] text-[var(--text-secondary)] border border-[var(--border-subtle)]",
        variant === "destructive" &&
          "bg-[color-mix(in_srgb,var(--bad)_15%,transparent)] text-[var(--bad)] border border-[color-mix(in_srgb,var(--bad)_35%,transparent)]",
        variant === "success" &&
          "bg-[color-mix(in_srgb,var(--ok)_15%,transparent)] text-[var(--ok)] border border-[color-mix(in_srgb,var(--ok)_35%,transparent)]",
        variant === "warning" &&
          "bg-[color-mix(in_srgb,var(--warn)_15%,transparent)] text-[var(--warn)] border border-[color-mix(in_srgb,var(--warn)_35%,transparent)]",
        variant === "outline" && "border border-[var(--border-strong)] text-[var(--text-secondary)]",
        className
      )}
      {...props}
    />
  );
}
