@{
    Severity = @('Error', 'Warning')
    ExcludeRules = @(
        # Scripts for a terminal and CI: what they print is for people.
        'PSAvoidUsingWriteHost',
        # Functions inside a script, not cmdlets.
        'PSUseShouldProcessForStateChangingFunctions',
        # Does not see the use in script blocks.
        'PSReviewUnusedParameter'
    )
}
