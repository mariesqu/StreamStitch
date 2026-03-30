import { activeTab, isProcessing } from "../../lib/store";
import Button from "../shared/Button";

interface ActionBarProps {
  onAction: () => void;
  onCancel: () => void;
}

export default function ActionBar(props: ActionBarProps) {
  const actionLabel = () => {
    switch (activeTab()) {
      case "download":
        return "Download & Merge";
      case "merge":
        return "Merge Files";
      case "batch":
        return "Batch Merge";
    }
  };

  return (
    <div class="flex justify-center gap-3 py-2 px-6">
      <Button
        variant="primary"
        onClick={props.onAction}
        disabled={isProcessing()}
        class="px-6 py-2.5 text-[14px]"
      >
        {actionLabel()}
      </Button>
      <Button
        variant="danger"
        onClick={props.onCancel}
        disabled={!isProcessing()}
      >
        Cancel
      </Button>
    </div>
  );
}
