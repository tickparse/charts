import { expect, test } from "@playwright/test";

test("attribution pill uses full-radius secondary button styling, reveals branding text on hover, and hides for license keys", async ({ page }) => {
  await page.goto("/");
  const result = await page.evaluate(async () => {
    const api = await import("/dist/aeris_charts_financial.js");
    const make_host = () => {
      const host = document.createElement("div");
      host.style.cssText = "position:fixed;left:16px;top:16px;width:320px;height:200px;z-index:10000";
      document.body.append(host);
      return host;
    };
    const host = make_host();
    const chart = await api.create_chart(host, { theme: "light" });
    const link = host.querySelector("a.aeris_charts-attribution");
    const light_style = getComputedStyle(link);
    const light_src = link?.querySelector("img")?.src ?? "";
    const light_bg = light_style.backgroundColor;
    const light_border = light_style.borderTopColor;
    const light_radius = light_style.borderTopLeftRadius;
    const label_text = link?.querySelector(".aeris_charts-attribution__label")?.textContent ?? "";
    const time_axis = chart.time_scale().height();
    const link_rect = link.getBoundingClientRect();
    const host_rect = host.getBoundingClientRect();

    chart.apply_options({ theme: "dark" });
    const dark_src = link?.querySelector("img")?.src ?? "";
    const dark_bg_var = link.style.getPropertyValue("--aeris-attr-bg");
    const dark_border_var = link.style.getPropertyValue("--aeris-attr-border");
    window.__attr_test = { host, chart };

    const licensed_host = make_host();
    const licensed = await api.create_chart(licensed_host, { licenseKey: "commercial-test-key" });
    const licensed_link = licensed_host.querySelector(".aeris_charts-attribution");
    licensed.remove();
    licensed_host.remove();
    return {
      href: link?.href,
      target: link?.target,
      rel: link?.rel,
      label: link?.getAttribute("aria-label"),
      label_text,
      light_src,
      dark_src,
      light_bg,
      light_border,
      light_radius,
      dark_bg_var,
      dark_border_var,
      rest_width: link_rect.width,
      rest_height: link_rect.height,
      bottom_gap: host_rect.bottom - link_rect.bottom,
      left_gap: link_rect.left - host_rect.left,
      time_axis,
      licensed_link: licensed_link === null,
    };
  });
  expect(result.href).toBe("https://aeristerminal.com/");
  expect(result.target).toBe("_blank");
  expect(result.rel).toBe("noopener noreferrer");
  expect(result.label).toBe("Charts by Aeris Terminal");
  expect(result.label_text).toBe("Charts by Aeris Terminal");
  expect(result.light_src.startsWith("data:image/png;base64,")).toBe(true);
  expect(result.dark_src.startsWith("data:image/png;base64,")).toBe(true);
  expect(result.dark_src).not.toBe(result.light_src);
  expect(result.light_radius).toBe("9999px");
  expect(result.light_bg).toBe("rgb(245, 245, 245)");
  expect(result.light_border).toBe("rgb(195, 195, 195)");
  expect(result.dark_bg_var).toBe("#2e2e2e");
  expect(result.dark_border_var).toBe("#555555");
  expect(result.rest_width).toBeCloseTo(28, 0);
  expect(result.rest_height).toBeCloseTo(28, 0);
  expect(result.bottom_gap).toBeCloseTo(result.time_axis + 8, 0);
  expect(result.left_gap).toBeCloseTo(8, 0);
  expect(result.licensed_link).toBe(true);

  const pill = page.locator("a.aeris_charts-attribution").last();
  await expect(pill).toHaveCSS("background-color", "rgb(46, 46, 46)");
  await expect(pill).toHaveCSS("border-top-color", "rgb(85, 85, 85)");

  // Hovering expands the pill to reveal the branding text; moving away collapses it back to a circle.
  await pill.hover();
  await expect.poll(async () => (await pill.boundingBox())?.width ?? 0).toBeGreaterThan(120);
  await page.mouse.move(4, 4);
  await expect.poll(async () => (await pill.boundingBox())?.width ?? 0).toBeLessThanOrEqual(30);

  const removed = await page.evaluate(() => {
    window.__attr_test.chart.remove();
    const gone = window.__attr_test.host.querySelector(".aeris_charts-attribution") === null;
    window.__attr_test.host.remove();
    delete window.__attr_test;
    return gone;
  });
  expect(removed).toBe(true);
});

test("custom branding API is strictly gated on a commercial license and lets licensees swap icon, text, and link", async ({ page }) => {
  await page.goto("/");
  const svg_light = "data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'><circle cx='8' cy='8' r='6' fill='%231da46e'/></svg>";
  const svg_dark = "data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'><circle cx='8' cy='8' r='6' fill='%232563eb'/></svg>";
  const result = await page.evaluate(async ({ svg_light, svg_dark }) => {
    const api = await import("/dist/aeris_charts_financial.js");
    const make_host = () => {
      const host = document.createElement("div");
      host.style.cssText = "position:fixed;left:16px;top:16px;width:320px;height:200px;z-index:10000";
      document.body.append(host);
      return host;
    };

    // Unlicensed chart creation with `branding` fails fast with `license_required`.
    const blocked_host = make_host();
    let create_error = null;
    try {
      await api.create_chart(blocked_host, {
        branding: { text: "Acme Desk", icon: svg_light },
      });
    } catch (error) {
      create_error = error?.code ?? null;
    }
    const blocked_canvases = blocked_host.querySelectorAll("canvas").length;
    blocked_host.remove();

    // Unlicensed live chart refuses `set_branding` and `apply_options({ branding })`, keeping Aeris attribution intact.
    const free_host = make_host();
    const free_chart = await api.create_chart(free_host, { theme: "dark" });
    let set_error = null;
    try {
      free_chart.set_branding({ text: "Unauthorized", icon: svg_dark });
    } catch (error) {
      set_error = error?.code ?? null;
    }
    let apply_error = null;
    try {
      free_chart.apply_options({ branding: false });
    } catch (error) {
      apply_error = error?.code ?? null;
    }
    const free_kept_aeris = free_host.querySelector("a.aeris_charts-attribution")?.href === "https://aeristerminal.com/";
    free_chart.remove();
    free_host.remove();

    // Licensed chart renders custom light/dark icon, text, and href, and validates URLs safely.
    const pro_host = make_host();
    const pro_chart = await api.create_chart(pro_host, {
      theme: "light",
      licenseKey: "commercial-test-key",
      branding: {
        text: "Powered by Acme Desk",
        icon: { light: svg_light, dark: svg_dark },
        href: "https://acme.example/charts",
      },
    });
    const pill_light = pro_host.querySelector("a.aeris_charts-attribution");
    const initial_href = pill_light?.href;
    const initial_text = pill_light?.querySelector(".aeris_charts-attribution__label")?.textContent;
    const initial_src = pill_light?.querySelector("img")?.src;

    pro_chart.apply_options({ theme: "dark" });
    const dark_src = pro_host.querySelector("a.aeris_charts-attribution img")?.src;

    let bad_href_error = null;
    try {
      pro_chart.set_branding({ text: "Bad", icon: svg_light, href: "javascript:alert(1)" });
    } catch (error) {
      bad_href_error = error?.code ?? null;
    }

    // Live update to a non-link custom pill works and stays visible on hover test.
    pro_chart.setBranding({ text: "Acme Internal", icon: svg_dark });
    const updated_tag = pro_host.querySelector(".aeris_charts-attribution")?.tagName;
    const updated_text = pro_host.querySelector(".aeris_charts-attribution__label")?.textContent;
    window.__brand_test = { host: pro_host, chart: pro_chart };

    return {
      create_error,
      blocked_canvases,
      set_error,
      apply_error,
      free_kept_aeris,
      initial_href,
      initial_text,
      initial_src_matches: initial_src === svg_light,
      dark_src_matches: dark_src === svg_dark,
      bad_href_error,
      updated_tag,
      updated_text,
    };
  }, { svg_light, svg_dark });

  expect(result).toEqual({
    create_error: "license_required",
    blocked_canvases: 0,
    set_error: "license_required",
    apply_error: "license_required",
    free_kept_aeris: true,
    initial_href: "https://acme.example/charts",
    initial_text: "Powered by Acme Desk",
    initial_src_matches: true,
    dark_src_matches: true,
    bad_href_error: "invalid_options",
    updated_tag: "DIV",
    updated_text: "Acme Internal",
  });

  // Custom branding pill animates open on hover and collapses on leave, then hides when cleared.
  const custom_pill = page.locator("div.aeris_charts-attribution").last();
  await custom_pill.hover();
  await expect.poll(async () => (await custom_pill.boundingBox())?.width ?? 0).toBeGreaterThan(90);
  await page.mouse.move(4, 4);
  await expect.poll(async () => (await custom_pill.boundingBox())?.width ?? 0).toBeLessThanOrEqual(30);

  const hidden = await page.evaluate(() => {
    window.__brand_test.chart.set_branding(false);
    const none = window.__brand_test.host.querySelector(".aeris_charts-attribution") === null;
    window.__brand_test.chart.remove();
    window.__brand_test.host.remove();
    delete window.__brand_test;
    return none;
  });
  expect(hidden).toBe(true);
});

test("general-only charts carry no attribution logo; a financial pane brings it back", async ({ page }) => {
  await page.goto("/");
  const result = await page.evaluate(async () => {
    const api = await import("/dist/aeris_charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "position:relative;width:350px;height:260px";
    document.body.append(host);
    const chart = await api.create_chart(host, {
      backend: "canvas2d", autoSize: false, theme: "light",
      initialPane: { horizontal_domain: { type: "category", scale: "point" } },
    });
    chart.resize(350, 260, 1);
    chart.add_axis({ id: "x", pane: 0, dimension: "x", scale: "point" });
    chart.add_axis({ id: "y", pane: 0, dimension: "y", scale: "linear" });
    chart.add_series("xy_line", { pane: 0, x_axis_id: "x", y_axis_id: "y" }).set_data([
      { x: "Jan", y: 1200 }, { x: "Feb", y: 1800 }, { x: "Mar", y: 2400 },
    ]);
    chart.apply_options({ generalLegend: { visible: true }, theme: "dark" });
    chart.render();
    const general_only = host.querySelectorAll("a").length;

    const financial = chart.add_pane(true);
    const financial_index = financial.pane_index();
    chart.add_series("line", { pane: financial_index }).set_data([
      { time: 1_700_000_000, value: 10 }, { time: 1_700_000_060, value: 12 },
    ]);
    chart.render();
    const mixed_is_financial = chart.pane_is_financial_time(financial_index);
    const mixed = host.querySelectorAll("a").length;
    const href = host.querySelector("a")?.href;

    chart.remove_pane(financial_index);
    chart.render();
    const after_removal = host.querySelectorAll("a").length;
    chart.remove();
    host.remove();
    return { general_only, mixed_is_financial, mixed, href, after_removal };
  });
  expect(result.general_only).toBe(0);
  expect(result.mixed_is_financial).toBe(true);
  expect(result.mixed).toBe(1);
  expect(result.href).toBe("https://aeristerminal.com/");
  expect(result.after_removal).toBe(0);
});

test("attribution logo sits inside a general bottom pane's plot corner, clear of axis labels", async ({ page }) => {
  await page.goto("/");
  const result = await page.evaluate(async () => {
    const api = await import("/dist/aeris_charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "position:relative;width:350px;height:370px";
    document.body.append(host);
    const chart = await api.create_chart(host, { backend: "canvas2d", autoSize: false });
    chart.resize(350, 370, 1);
    chart.add_series("line").set_data([
      { time: 1_700_000_000, value: 10 }, { time: 1_700_000_060, value: 12 },
    ]);
    const general = chart.add_pane({ preserve_empty: true, horizontal_domain: { type: "category", scale: "point" } });
    const pane = general.pane_index();
    chart.add_axis({ id: "x", pane, dimension: "x", scale: "point" });
    chart.add_axis({ id: "y", pane, dimension: "y", scale: "linear" });
    chart.add_series("xy_line", { pane, x_axis_id: "x", y_axis_id: "y" }).set_data([
      { x: "Jan", y: 1200 }, { x: "Feb", y: 1800 }, { x: "Mar", y: 2400 },
    ]);
    chart.render();
    const measure = () => {
      const link = host.querySelector("a").getBoundingClientRect();
      const box = host.getBoundingClientRect();
      return { left_gap: link.left - box.left, bottom_gap: box.bottom - link.bottom };
    };
    const plain = measure();
    const plot_left = chart.panes()[pane].get_geometry().left;
    chart.apply_options({ generalLegend: { visible: true } });
    chart.render();
    const with_legend = measure();
    chart.remove();
    host.remove();
    return { plain, with_legend, plot_left };
  });
  expect(result.plot_left).toBeGreaterThan(20);
  expect(result.plain.left_gap).toBeCloseTo(result.plot_left + 8, 0);
  // Above the X-axis tick strip, not over the bottom-left tick labels.
  expect(result.plain.bottom_gap).toBeGreaterThan(8 + 15);
  expect(result.with_legend.bottom_gap).toBeGreaterThan(result.plain.bottom_gap + 10);
});

test("attribution and custom branding pills automatically clear built-in, named, and stacked left price scales", async ({ page }) => {
  await page.goto("/");
  const result = await page.evaluate(async () => {
    const api = await import("/dist/aeris_charts_financial.js");
    const make_host = () => {
      const host = document.createElement("div");
      host.style.cssText = "position:fixed;left:16px;top:16px;width:480px;height:280px;z-index:10000";
      document.body.append(host);
      return host;
    };
    const sample = (offset) => [
      { time: 1_700_000_000, value: 180 + offset },
      { time: 1_700_000_060, value: 192.51 + offset },
      { time: 1_700_000_120, value: 210 + offset },
    ];
    const measure_pill = (host, chart) => {
      const pill = host.querySelector(".aeris_charts-attribution").getBoundingClientRect();
      const box = host.getBoundingClientRect();
      return {
        left_gap: pill.left - box.left,
        pane_left: chart.panes()[0].get_geometry().left,
      };
    };

    const host = make_host();
    const chart = await api.create_chart(host, { backend: "canvas2d", autoSize: false });
    chart.resize(480, 280, 1);
    const main = chart.add_series("line");
    main.set_data(sample(0));
    const right_only = measure_pill(host, chart);

    // Adding a named left price scale must immediately shift the pill right of the scale.
    const cmp = chart.add_series("line");
    cmp.set_data(sample(10));
    chart.add_price_scale({ id: "cmp-left", side: "left", visible: true }, 0);
    cmp.move_to_price_scale("cmp-left");
    const named_left = measure_pill(host, chart);
    const named_width = chart.price_scale("cmp-left", 0).width();

    // Stacking the built-in left scale pushes the pill past both left scales combined.
    chart.apply_options({ leftPriceScale: { visible: true } });
    const stacked_left = measure_pill(host, chart);
    const builtin_width = chart.price_scale("left", 0).width();

    // Moving the named scale right and hiding the built-in left scale returns the pill to 8 px.
    chart.move_price_scale("cmp-left", "right", 0, 0);
    chart.apply_options({ leftPriceScale: { visible: false } });
    const restored = measure_pill(host, chart);

    chart.remove();
    host.remove();

    // Verify commercial custom branding inherits the exact same automatic left-scale clearance.
    const brand_host = make_host();
    const branded = await api.create_chart(brand_host, {
      backend: "canvas2d",
      autoSize: false,
      licenseKey: "commercial-test-key",
      branding: { text: "Desk Pro" },
    });
    branded.resize(480, 280, 1);
    const b_series = branded.add_series("line");
    b_series.set_data(sample(0));
    branded.add_price_scale({ id: "brand-left", side: "left", visible: true }, 0);
    b_series.move_to_price_scale("brand-left");
    const branded_left = measure_pill(brand_host, branded);
    branded.remove();
    brand_host.remove();

    return { right_only, named_left, named_width, stacked_left, builtin_width, restored, branded_left };
  });

  expect(result.right_only.pane_left).toBe(0);
  expect(result.right_only.left_gap).toBeCloseTo(8, 0);

  expect(result.named_width).toBeGreaterThan(20);
  expect(result.named_left.pane_left).toBeCloseTo(result.named_width, 1);
  expect(result.named_left.left_gap).toBeCloseTo(result.named_left.pane_left + 8, 0);

  expect(result.builtin_width).toBeGreaterThan(20);
  expect(result.stacked_left.pane_left).toBeGreaterThan(result.named_left.pane_left + 15);
  expect(result.stacked_left.left_gap).toBeCloseTo(result.stacked_left.pane_left + 8, 0);

  expect(result.restored.pane_left).toBe(0);
  expect(result.restored.left_gap).toBeCloseTo(8, 0);

  expect(result.branded_left.pane_left).toBeGreaterThan(20);
  expect(result.branded_left.left_gap).toBeCloseTo(result.branded_left.pane_left + 8, 0);
});
