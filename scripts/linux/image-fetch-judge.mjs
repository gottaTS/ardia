export function problems({ failed, shown, local, rows }, fixed) {
  const at = (name) => rows.find((row) => row.case === name);
  const found = failed ? [failed] : [];
  for (const name of ["public-icon", "public-art", "public-saved", "publicHttps-saved", "publicHttps-art"]) if (!at(name)?.appReachedEnd) found.push(`${name} did not load`);
  if (shown && shown.savedPublicIcon < 100) found.push("the saved public icon is not on screen");
  if (!local?.page) found.push("the local page never asked for its own icon");
  if (shown && shown.localPageIcon < 100) found.push("the local page lost its icon");
  const blocked = rows.filter((row) => row.end !== "loads" && /-(saved|art)$/.test(row.case));
  if (blocked.length !== 8) found.push(`${blocked.length} blocked cases, not 8`);
  if (!fixed) {
    for (const row of blocked) if (!row.appReachedEnd) found.push(`${row.case} doesn't show the problem, so this side proves nothing`);
    return found;
  }
  for (const row of rows) if (row.end !== "loads" && row.appReachedEnd) found.push(`${row.case} reached the blocked server`);
  if (local?.app) found.push("the app fetched the local page's icon itself");
  if (!["privateDirect-saved", "privateRedirect-saved", "downgradeFirst-saved", "downgradeLater-saved"].every((name) => at(name))) found.push("a case is missing");
  for (const name of ["privateRedirect-saved", "downgradeFirst-saved", "downgradeLater-saved", "privateRedirect-art", "downgradeFirst-art", "downgradeLater-art"]) if (!at(name)?.appAsked) found.push(`${name} was never asked for, so it proves nothing`);
  if (shown?.savedPrivateIcon) found.push("the saved private icon is on screen");
  return found;
}
