import { useEffect, useId, useRef } from "react";
import { t } from "../../shared/i18n";
import type { ShellMenu } from "./useShellMenu";
import "./shellmenu.css";

/** The first-launch question about the right-click menu. Closing it is the same as "Not now".
 * A modal `<dialog>`: the page behind cannot be reached, and Escape works wherever the focus is. */
export function ShellMenuDialog({ menu }: { menu: ShellMenu }) {
  const titleId = useId();
  const bodyId = useId();
  const dialog = useRef<HTMLDialogElement>(null);
  const addRef = useRef<HTMLButtonElement>(null);
  const detail = menu.error();

  useEffect(() => {
    const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (!dialog.current?.open) dialog.current?.showModal();
    addRef.current?.focus();
    return () => before?.focus();
  }, []);

  return (
    <dialog
      ref={dialog}
      className="dlg"
      aria-labelledby={titleId}
      aria-describedby={bodyId}
      // Escape: the answer closes the dialog, not the browser; ignored while adding
      onCancel={(event) => {
        event.preventDefault();
        if (!menu.busy) menu.dismiss();
      }}
      // a second Escape closes it whatever the above says: count it as "Not now"
      onClose={menu.dismiss}
    >
      <h2 className="dlg-title" id={titleId}>
        {t("menuAsk.title")}
      </h2>
      <p className="dlg-body" id={bodyId}>
        {t("menuAsk.body")}
      </p>
      <div role="alert">
        {detail !== null && <p className="dlg-error">{`${t("menuAsk.failed")}: ${detail}`}</p>}
      </div>
      <div className="dlg-actions">
        <button type="button" className="btn" onClick={menu.dismiss} disabled={menu.busy}>
          {t("menuAsk.later")}
        </button>
        <button type="button" className="btn btn-primary" ref={addRef} onClick={menu.add} disabled={menu.busy}>
          {t("menuAsk.add")}
        </button>
      </div>
    </dialog>
  );
}
