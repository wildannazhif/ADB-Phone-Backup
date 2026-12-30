import * as React from "react";
import { cn } from "@/lib/utils";

export interface AlertProps extends React.HTMLAttributes<HTMLDivElement> {
  variant?: "default" | "destructive" | "warning" | "success";
}

export function Alert({ className, variant = "default", ...props }: AlertProps) {
  return (
    <div
      role="alert"
      className={cn(
        "flex items-center gap-3 rounded-2xl border px-4 py-3 text-[13px]",
        variant === "default" &&
          "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-primary)]",
        variant === "destructive" &&
          "border-[color-mix(in_srgb,var(--bad)_40%,transparent)] bg-[color-mix(in_srgb,var(--bad)_12%,transparent)] text-[var(--text-primary)]",
        variant === "warning" &&
          "border-[color-mix(in_srgb,var(--warn)_40%,transparent)] bg-[color-mix(in_srgb,var(--warn)_12%,transparent)] text-[var(--text-primary)]",
        variant === "success" &&
          "border-[color-mix(in_srgb,var(--ok)_40%,transparent)] bg-[color-mix(in_srgb,var(--ok)_12%,transparent)] text-[var(--text-primary)]",
        className
      )}
      {...props}
    />
  );
}
