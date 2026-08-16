import { AlertTriangle } from "lucide-react";
import type { AppSettings, BalanceResult } from "../types";
import {
  convertAmount,
  currencySymbol,
  effectiveRates,
  formatMoney,
  type RatesMap,
} from "../services/format";
import { Card } from "./ui";
import { normalizeLang, t } from "../i18n";

function balanceLevel(
  balance: BalanceResult | null,
  settings: AppSettings,
): { level: "ok" | "low" | "critical"; label: string } | null {
  if (!balance?.data?.balance_infos?.length) return null;
  const total = Number(balance.data.balance_infos[0].total_balance);
  if (
    settings.critical_balance_warning_enabled &&
    total < settings.critical_balance_threshold
  ) {
    return { level: "critical", label: "Critical Balance" };
  }
  if (settings.low_balance_warning_enabled && total < settings.low_balance_threshold) {
    return { level: "low", label: "Low Balance" };
  }
  return null;
}

/** Render one balance part (total / topped-up / granted) in the display
 *  currency when a rate exists, otherwise in its native currency. */
function formatBalancePart(
  raw: string | number,
  from: string,
  to: string,
  rates: RatesMap,
): string {
  const amount = Number(raw) || 0;
  const converted = convertAmount(amount, from, to, rates);
  if (converted != null && from.toUpperCase() !== to.toUpperCase()) {
    return `${currencySymbol(to)} ${converted.toFixed(2)}`;
  }
  return `${currencySymbol(from)} ${amount.toFixed(2)}`;
}

export function BalanceCard({
  balance,
  settings,
}: {
  balance: BalanceResult | null;
  settings: AppSettings;
}) {
  const info = balance?.data?.balance_infos?.[0];
  const lang = normalizeLang(settings.language);
  const warn = balanceLevel(balance, settings);
  const rates = effectiveRates(settings);
  const display = settings.currency || "CNY";
  /** Converted total in the display currency, when a rate exists. */
  const converted = info
    ? convertAmount(Number(info.total_balance), info.currency, display, rates)
    : null;
  const convertedNote =
    converted != null &&
    (info?.currency || "CNY").toUpperCase() !== display.toUpperCase()
      ? t(lang, "bal.convertedNote")
          .replace("{from}", (info?.currency || "CNY").toUpperCase())
          .replace("{to}", display.toUpperCase())
      : null;

  return (
      <Card className="balance-card" title={t(lang, "ov.balance")}>
      {!balance?.data ? (
        <div className="balance-empty">
          {balance?.status === "no-key" ? t(lang, "bal.noKey") : t(lang, "bal.noData")}
        </div>
      ) : (
        <>
          {info && (
            <div className="balance-main">
              <div className="balance-amount">
                {converted != null &&
                (info.currency || "CNY").toUpperCase() !== display.toUpperCase()
                  ? `${currencySymbol(display)} ${converted.toFixed(2)}`
                  : `${currencySymbol(info.currency)} ${Number(info.total_balance).toFixed(2)}`}
              </div>
              {convertedNote && <div className="balance-converted-note">{convertedNote}</div>}
              <div className="balance-split">
                <span>
                  {t(lang, "bal.recharge")}{" "}
                  {formatBalancePart(info.topped_up_balance, info.currency, display, rates)}
                </span>
                <span>
                  {t(lang, "bal.bonus")}{" "}
                  {formatBalancePart(info.granted_balance, info.currency, display, rates)}
                </span>
              </div>
              <div className="balance-available">
                <span className={`dot ${balance.data.is_available ? "st-ok" : "st-warn"}`} />
                {balance.data.is_available ? t(lang, "bal.available") : t(lang, "bal.unavailable")}
              </div>
            </div>
          )}
          {balance.data.balance_infos.length > 1 && (
            <div className="balance-multi">
              {balance.data.balance_infos.slice(1).map((b) => (
                <div key={b.currency} className="balance-extra">
                  {b.currency}: {formatBalancePart(b.total_balance, b.currency, display, rates)}
                </div>
              ))}
            </div>
          )}
          {warn && (
            <div className={`balance-warning warn-${warn.level}`}>
              <AlertTriangle size={14} />
              <span>
                {warn.label} — {info ? formatMoney(Number(info.total_balance), info.currency) : ""} remaining
              </span>
            </div>
          )}
        </>
      )}
    </Card>
  );
}
