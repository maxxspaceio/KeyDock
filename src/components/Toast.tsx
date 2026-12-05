import { useEffect } from "react";

import { Icon } from "./Icon";

export interface ToastMessage {
  id: number;
  message: string;
  type: "success" | "error" | "info";
}

export function Toast({
  toast,
  onDismiss,
}: {
  toast: ToastMessage;
  onDismiss: () => void;
}) {
  useEffect(() => {
    const timer = window.setTimeout(onDismiss, toast.type === "error" ? 5200 : 3200);
    return () => window.clearTimeout(timer);
  }, [toast.id, toast.type, onDismiss]);

  return (
    <div className={`toast toast-${toast.type}`} role="status">
      <span className="toast-icon">
        <Icon
          name={toast.type === "success" ? "check" : toast.type === "error" ? "alert" : "info"}
          size={16}
        />
      </span>
      <span className="toast-message">{toast.message}</span>
      <button className="toast-close" onClick={onDismiss} aria-label="关闭提示">
        <Icon name="close" size={14} />
      </button>
    </div>
  );
}
