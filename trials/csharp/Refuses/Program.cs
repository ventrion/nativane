using Nativane;
new App("org.example.Wrong").Run(ui =>
{
    var count = ui.State(0); var name = ui.State("");
    ui.Label().Text(1);                                   // 5 a number is no text
    ui.Label().Text(count);                               // 6 a state of numbers neither
    ui.Label().Gap(1);                                    // 7 a Label has no gap
    ui.Button().OnChange(() => { });                      // 8 nor a Button a change
    ui.Column().Child(ui.Window());                       // 9 a Window is no child
    ui.Table().Children(ui.Label());                      // 10 only TableColumns
    ui.Checkbox().OnChange((string s) => { });            // 11 the payload
    ui.Column().Align(Justify.End);                       // 12 another enum
    ui.Column().Align(104);                               // 13 a number for an enum
    count.Value = "a";                                    // 14
    if (count) { }                                        // 15 a signal is no condition
    count.Map(async n => { await Task.Delay(n); return n; }); // 16 async computation
    count.Map(async n => { await Task.Delay(n); }); count.Combine(name, async (n, t) => { await Task.Delay(n); return t; }); count.Combine(name, async (n, t) => { await Task.Delay(n); });
    ui.Label().Text(null);                                // 17
    ui.Checkbox().OnChange(name.Set);                     // 18 a text for a truth value
    ui.Slider().Value(count);                             // 19 whole numbers for a slider: refused, must it be?
});
new App("org.example.Wrong").Run(async ui => { await Task.Delay(1); ui.Window(); }); // 21
