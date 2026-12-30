import * as React from "react";
import { cn } from "@/lib/utils";

export interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: "default" | "ghost" | "destructive" | "outline";
  size?: "sm" | "default" | "lg";
}

export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant = "default", size = "default", type = "button", ...props }, ref) => (
    <button
      ref={ref}
      type={type}
      className={cn(
        "inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-[14px] font-semibold transition-all disabled:pointer-events-none disabled:opacity-45 [&_svg]:size-4 [&_svg]:shrink-0",
        variant === "default" && "btn-accent",
        variant === "ghost" &&
          "bg-[var(--bg-elevated)] text-[var(--text-primary)] border border-[var(--border-subtle)] shadow-[inset_0_1px_0_var(--specular)] hover:brightness-110",
        variant === "outline" &&
          "bg-transparent text-[var(--text-secondary)] border border-[var(--border-strong)] hover:text-[var(--text-primary)]",
        variant === "destructive" &&
          "bg-[color-mix(in_srgb,var(--bad)_18%,transparent)] text-[var(--bad)] border border-[color-mix(in_srgb,var(--bad)_40%,transparent)] hover:brightness-110",
        size === "sm" && "h-8 px-3 text-xs rounded-[11px]",
        size === "default" && "h-10 px-4 text-[13.5px]",
        size === "lg" && "h-12 px-6 text-sm rounded-[15px]",
        className
      )}
      {...props}
    />
  )
);
Button.displayName = "Button";
