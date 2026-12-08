using AiTranslate.Core.Interaction;
using Xunit;

namespace AiTranslate.Core.Tests.Interaction;

public class PopupPositionerTests
{
    [Fact]
    public void Place_prefers_right_below()
    {
        var area = new WorkArea(0, 0, 1920, 1080);
        Assert.Equal((512, 312), PopupPositioner.Place(500, 300, 400, 200, area));
    }

    [Fact]
    public void Place_flips_left_when_right_edge_overflows()
    {
        var area = new WorkArea(0, 0, 1920, 1080);
        Assert.Equal((1288, 300 + 12), PopupPositioner.Place(1700, 300, 400, 200, area));
    }

    [Fact]
    public void Place_flips_up_when_bottom_edge_overflows()
    {
        var area = new WorkArea(0, 0, 1920, 1080);
        Assert.Equal((500 + 12, 688), PopupPositioner.Place(500, 900, 400, 200, area));
    }

    [Fact]
    public void Place_handles_negative_work_area_origin()
    {
        var area = new WorkArea(-1920, 0, 1920, 1080);
        Assert.Equal((-1903, 7), PopupPositioner.Place(-1915, -5, 400, 200, area));
    }

    [Fact]
    public void Place_clamps_when_popup_is_taller_than_work_area()
    {
        var area = new WorkArea(0, 0, 1920, 150);
        Assert.Equal((512, 0), PopupPositioner.Place(500, 100, 400, 200, area));
    }
}
