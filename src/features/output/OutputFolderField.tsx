import { errorMessage } from "../../shared/errors";
import { t } from "../../shared/i18n";
import { FolderIcon } from "../../shared/ui/icons";
import type { OutputFolder } from "./useOutputFolder";
import "./output.css";

/** The output folder with its buttons and notices. Used by every tool and by the settings. */
export function OutputFolderField({ folder }: { folder: OutputFolder }) {
  const { dir, ready, custom, picking, notice } = folder;
  return (
    <div className="output-field">
      <div className="output-row">
        <div className="output-box">
          <FolderIcon />
          {!ready ? (
            <span className="output-path muted">…</span>
          ) : dir === null ? (
            <span className="output-path">—</span>
          ) : (
            <span className="output-path mono" title={dir}>
              {dir}
            </span>
          )}
          <button type="button" className="btn btn-small" onClick={folder.change} disabled={picking}>
            {t("output.change")}
          </button>
        </div>
        {custom && (
          <button type="button" className="btn-quiet" onClick={folder.useDownloads} disabled={picking}>
            {t("output.useDownloads")}
          </button>
        )}
      </div>
      <div role="status">
        {ready && dir === null && <p className="output-notice">{t("output.nextToOriginal")}</p>}
        {notice?.kind === "gone" && (
          <p className="output-notice">{t("output.gone", { path: notice.path })}</p>
        )}
        {notice?.kind === "pickFailed" && (
          <p className="output-notice">{`${t("output.pickFailed")}: ${errorMessage(notice.error)}`}</p>
        )}
      </div>
    </div>
  );
}
