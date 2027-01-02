// The methods of nodes, and the functions that they take.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using static Nativane.Tests.Library;
using static Nativane.Tests.Support;

namespace Nativane.Tests;

internal static class NodeTests
{
    public static void Children_are_added_moved_and_taken_away()
    {
        Run(Children);

        static IEnumerable Children(Ui ui)
        {
            var labels = new[] { "a", "b", "c" }.Select(text => ui.Label().Id(text)).ToArray();
            var column = ui.Column().Child(labels[2]).Insert(0, labels[0]).Insert(1, labels[1]);
            ui.Window().Child(column);
            string Order()
            {
                var all = Describe(column);
                return string.Join(" ", "abc".OrderBy(id => all.IndexOf($"\"{id}\"")));
            }
            Check.Equal("a b c", Order());
            yield return null;
            column.Children(labels[0]);
            Check.Equal("b c a", Order());
            labels[1].Detach();
            labels[2].Destroy();
            yield return null;
            column.Children([labels[1]]);
            Check.Contains("Label", Describe(labels[1]));
            column.Clear();
            Check.That(!Describe(column).Contains("Label"));
        }
    }

    public static void A_wrong_place_of_a_node_is_named() =>
        Check.Lines(
            [
                "Window.Child: a Window takes only one child",
                "Column.Insert: takes a position counted from 0, not -1",
                "Column.Insert: index 7 is past the end of 0 children",
            ],
            Refusal(ui =>
            {
                ui.Window().Child(ui.Label()).Child(ui.Label());
                ui.Column().Insert(-1, ui.Label()).Insert(7, ui.Label());
            }));

    public static void Handlers_get_the_payload_and_replace_each_other()
    {
        var heard = new List<string>();
        Run(Handlers);
        Check.Lines(["click", "method", "task", "True", "40", "typed a", "B"], heard);

        IEnumerable Handlers(Ui ui)
        {
            void Method() => heard.Add("method");
            async Task Later()
            {
                await Task.CompletedTask;
                heard.Add("task");
            }
            var buttons = new[]
            {
                ui.Button().OnClick(() => heard.Add("never")).OnClick(() => heard.Add("click")),
                ui.Button().OnClick(Method),
                ui.Button().OnClick(Later),
            };
            var checkbox = ui.Checkbox().OnChange(isOn => heard.Add($"{isOn}"));
            var slider = ui.Slider().OnChange(number => heard.Add($"{number}"));
            var input = ui.TextInput().OnChange(async text =>
            {
                await Task.CompletedTask;
                heard.Add($"typed {text}");
            });
            var select = ui.Select().Options("A", "B").OnChange(heard.Add);
            ui.Window().Child(ui.Column().Children(buttons)
                .Children(checkbox, slider, input, select));
            yield return null;
            foreach (var button in buttons)
            {
                Perform(button, "click");
            }
            Perform(checkbox, "toggle");
            Perform(slider, "number 40");
            Perform(input, "type a");
            Perform(select, "type B");
            foreach (var wait in Until(() => heard.Count == 7))
            {
                yield return wait;
            }
        }
    }
}
