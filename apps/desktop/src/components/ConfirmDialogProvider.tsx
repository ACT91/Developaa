import {
  createContext,
  useCallback,
  useContext,
  useRef,
  useState,
  type ReactNode,
} from "react";

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "./ui/alert-dialog";

export interface ConfirmDialogOptions {
  title: string;
  description?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  destructive?: boolean;
}

export interface AlertDialogOptions {
  title: string;
  description?: string;
  actionLabel?: string;
}

interface ConfirmDialogContextValue {
  confirm: (options: ConfirmDialogOptions) => Promise<boolean>;
  alert: (options: AlertDialogOptions) => Promise<void>;
}

type DialogRequest =
  | {
      kind: "confirm";
      options: ConfirmDialogOptions;
      resolve: (confirmed: boolean) => void;
    }
  | {
      kind: "alert";
      options: AlertDialogOptions;
      resolve: () => void;
    };

const ConfirmDialogContext = createContext<ConfirmDialogContextValue | null>(
  null
);

export function ConfirmDialogProvider({ children }: { children: ReactNode }) {
  const [request, setRequest] = useState<DialogRequest | null>(null);
  const requestRef = useRef<DialogRequest | null>(null);

  const openRequest = useCallback((next: DialogRequest) => {
    const current = requestRef.current;
    if (current) {
      if (current.kind === "confirm") current.resolve(false);
      else current.resolve();
    }
    requestRef.current = next;
    setRequest(next);
  }, []);

  const finish = useCallback((confirmed: boolean) => {
    const current = requestRef.current;
    if (!current) return;
    requestRef.current = null;
    if (current.kind === "confirm") current.resolve(confirmed);
    else current.resolve();
    setRequest(null);
  }, []);

  const confirm = useCallback(
    (options: ConfirmDialogOptions) =>
      new Promise<boolean>((resolve) => {
        openRequest({ kind: "confirm", options, resolve });
      }),
    [openRequest]
  );

  const alert = useCallback(
    (options: AlertDialogOptions) =>
      new Promise<void>((resolve) => {
        openRequest({ kind: "alert", options, resolve });
      }),
    [openRequest]
  );

  const isConfirm = request?.kind === "confirm";
  const options = request?.options;

  return (
    <ConfirmDialogContext.Provider value={{ confirm, alert }}>
      {children}
      <AlertDialog
        open={request !== null}
        onOpenChange={(open) => {
          if (!open && requestRef.current) {
            finish(requestRef.current.kind === "confirm" ? false : true);
          }
        }}
      >
        <AlertDialogContent size="sm">
          <AlertDialogHeader>
            <AlertDialogTitle>{options?.title}</AlertDialogTitle>
            {options?.description ? (
              <AlertDialogDescription>
                {options.description}
              </AlertDialogDescription>
            ) : null}
          </AlertDialogHeader>
          <AlertDialogFooter>
            {isConfirm ? (
              <AlertDialogCancel onClick={() => finish(false)}>
                {request?.kind === "confirm" &&
                request.options.cancelLabel
                  ? request.options.cancelLabel
                  : "Cancel"}
              </AlertDialogCancel>
            ) : null}
            <AlertDialogAction
              variant={
                isConfirm &&
                request?.kind === "confirm" &&
                request.options.destructive
                  ? "destructive"
                  : "default"
              }
              onClick={() => finish(true)}
            >
              {isConfirm && request?.kind === "confirm"
                ? request.options.confirmLabel ?? "Continue"
                : request?.kind === "alert"
                  ? request.options.actionLabel ?? "OK"
                  : "OK"}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </ConfirmDialogContext.Provider>
  );
}

export function useConfirmDialog(): ConfirmDialogContextValue {
  const context = useContext(ConfirmDialogContext);
  if (!context) {
    throw new Error(
      "useConfirmDialog must be used within ConfirmDialogProvider"
    );
  }
  return context;
}
