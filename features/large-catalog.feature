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
    Then I can check the scope before choosing any files
    And no files are moved without my confirmation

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
