// Smoke test until the first requirement exists. Real tests carry an at-req comment.
namespace App.Tests;

public class ProgramTests
{
    [Fact]
    public void VersionIsSet() => Assert.False(string.IsNullOrEmpty(Program.Version));

    [Fact]
    public void MainReturnsZero() => Assert.Equal(0, Program.Main([]));
}
