// Filter chips for a long reference table. The page wraps one markdown table in
// `<div class="table-filter" data-filter="Pack">`, naming the column to filter
// by; the chips are that column's different values in table order, with counts.
// `data-filter-hide` hides the column itself. Without JavaScript the reader gets
// the full table.
export function initTableFilters(): void {
    document
        .querySelectorAll<HTMLElement>(".table-filter")
        .forEach((host) => initTableFilter(host));
}

function initTableFilter(host: HTMLElement): void {
    const name = host.dataset.filter ?? "";
    const table = host.querySelector("table");
    const headers = Array.from(table?.tHead?.rows[0]?.cells ?? []);
    const column = headers.findIndex((h) => h.textContent?.trim() === name);
    if (!table || column === -1) {
        console.error(`table-filter: no table with a "${name}" column`);
        return;
    }

    const rows = Array.from(table.tBodies[0].rows);
    const valueOf = (row: HTMLTableRowElement): string =>
        row.cells[column].textContent?.trim() ?? "";
    const counts = new Map<string, number>();
    for (const row of rows)
        counts.set(valueOf(row), (counts.get(valueOf(row)) ?? 0) + 1);

    if (host.dataset.filterHide !== undefined) {
        headers[column].hidden = true;
        for (const row of rows) row.cells[column].hidden = true;
    }

    const bar = document.createElement("div");
    bar.className = "table-filter__chips";
    bar.setAttribute("role", "group");
    bar.setAttribute("aria-label", `Filter by ${name.toLowerCase()}`);
    const chips: HTMLButtonElement[] = [];
    const addChip = (label: string, count: number, value?: string): void => {
        const chip = document.createElement("button");
        chip.type = "button";
        chip.className = "widget__btn";
        const number = document.createElement("span");
        number.textContent = String(count);
        chip.append(label, " ", number);
        chip.addEventListener("click", () => {
            for (const row of rows)
                row.hidden = value !== undefined && valueOf(row) !== value;
            for (const other of chips) {
                other.classList.toggle("is-on", other === chip);
                other.setAttribute("aria-pressed", String(other === chip));
            }
        });
        chips.push(chip);
        bar.appendChild(chip);
    };
    addChip("All", rows.length);
    counts.forEach((count, value) => addChip(value, count, value));
    chips[0].click();
    host.prepend(bar);
}
