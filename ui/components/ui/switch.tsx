import { cn } from "@/lib/utils";

export interface SwitchProps {
  checked?: boolean;
  onCheckedChange?: (checked: boolean) => void;
  disabled?: boolean;
  className?: string;
  "aria-label"?: string;
}

export function Switch({ checked, onCheckedChange, disabled, className, ...props }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={!!checked}
      disabled={disabled}
      onClick={() => onCheckedChange?.(!checked)}
      className={cn(
        "relative h-[27px] w-[47px] shrink-0 cursor-pointer rounded-full shadow-[inset_0_1px_3px_rgba(0,0,0,0.25)] transition-colors duration-200 disabled:cursor-not-allowed disabled:opacity-45",
        checked ? "accent-gradient" : "bg-[var(--track)]",
        className
      )}
      {...props}
    >
      <span
        className={cn(
          "absolute top-[3px] h-[21px] w-[21px] rounded-full bg-white shadow-[0_2px_7px_rgba(0,0,0,0.35)] transition-all duration-200",
          checked ? "left-[23px]" : "left-[3px]"
        )}
      />
    </button>
  );
}
