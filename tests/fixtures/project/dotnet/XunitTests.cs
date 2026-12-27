namespace Ledger.Xunit;

public class AccountTests
{
    // r[verify dotnet.xunit.balance]
    [Fact]
    public void KeepsBalance()
    {
        Assert.Equal(2, 1 + 1);
    }

    // r[verify dotnet.xunit.theory]
    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    public void RejectsNegativeAmounts(int amount)
    {
        Assert.True(amount > 0);
    }

    [Fact(Skip = "pending settlement hook")]
    public void SkippedCase()
    {
        Assert.True(true);
    }

    [Fact]
    public void FailingCase()
    {
        Assert.Equal(3, 1 + 1);
    }
}
