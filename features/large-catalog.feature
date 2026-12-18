Feature: Review a large project collection
  As a developer sorting through older projects
  I want important local work to stand out automatically
  So that I can choose which copies to keep or tidy

  Scenario: Find quiet projects automatically
    Given my catalog contains older projects
    When background checks finish
    Then I can find quiet projects without requesting another check

  Scenario: Prioritize unfinished work
    Given some related copies contain changes
    And other projects have been quiet
    When I review observations by priority
    Then unfinished work appears before routine housekeeping

  Scenario: Select matching projects
    Given I have narrowed my project list
    When I select all matches
    Then hidden projects remain unselected
    And later matches are not added to my selection

  Scenario: Review selected projects for cleanup
    Given I have selected projects
    When I review cleanup
    Then I see which projects are in scope with only verified output checked
    And no files are moved or deleted without my confirmation

  Scenario: Decide separately for each archive
    Given I have selected projects for archiving
    When I approve an archive and skip the next
    Then only the approved archive is created
    And the original projects are unchanged

  Scenario: A project leaves the unchecked list
    Given I selected projects still waiting for checks
    When a completed check takes a project out of view
    Then that project is excluded from the pending selection

  Scenario: Make room for the selected project
    Given I am reading project details beside my results
    When I collapse the observations in the details pane
    Then I keep my selection and have more room to read

  @pa_7_3
  Scenario: Keep working while results change
    Given I have checked 35 matching projects and am reading one that stays in the results
    When a background refresh removes two matches and adds a new one
    Then the 33 unchanged selections remain checked and the new match is unchecked
    And I see that two selections left the results
    And the project I was reading stays in view

  @pa_7_3
  Scenario: Continue after the first group
    Given I selected 35 projects for ordinary cleanup
    And the first 32 have completed successfully
    When I continue the review
    Then I see the remaining three projects without selecting them again
    And those projects await their own confirmation

  @pa_7_3
  Scenario: Keep incomplete projects available without repeating their review
    Given I declined an output folder in the first group
    And another project could not finish cleanup
    When I continue to the next group
    Then only projects awaiting their first review appear
    And the incomplete projects stay selected for a separate decision

  @pa_7_3
  Scenario: A replacement never inherits a selection
    Given a selected checkout has moved
    When a different project appears at its old location
    Then neither project is checked automatically
    And the old approval cannot authorize cleanup in either project

  @pa_7_2
  Scenario: Find the largest build folders without opening every project
    Given two older projects have measured build output of 800 MB and 4 GB
    And another project has no size estimate
    When I sort the results by build output size
    Then the 4 GB project comes first and the unmeasured project appears last as unknown
    And the sizes are labeled as apparent build output without promising savings

  @pa_7_2
  Scenario: Cancel a size check without disturbing the shortlist
    Given I have filtered the library to older projects
    And a size check is in progress
    When I cancel the check
    Then the older projects remain available in their previous order
    And partial measurements do not replace the results
    And I can start another size check
