import type { JSX } from "solid-js";

interface ButtonProps {
  children: JSX.Element;
  onClick?: () => void;
  variant?: "primary" | "danger" | "secondary";
  disabled?: boolean;
  class?: string;
}

export default function Button(props: ButtonProps) {
  const variant = () => props.variant ?? "secondary";

  const baseClasses =
    "px-4 py-2 rounded-md font-semibold text-sm transition-colors duration-100 cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed";

  const variantClasses = () => {
    switch (variant()) {
      case "primary":
        return "bg-accent-green hover:bg-accent-green-hover text-white";
      case "danger":
        return "bg-accent-red hover:bg-accent-red-hover text-white";
      default:
        return "bg-bg-elevated hover:bg-border text-text-secondary";
    }
  };

  return (
    <button
      class={`${baseClasses} ${variantClasses()} ${props.class ?? ""}`}
      onClick={props.onClick}
      disabled={props.disabled}
    >
      {props.children}
    </button>
  );
}
