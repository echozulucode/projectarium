@PA-I68
Feature: Older projects with the most space to reclaim
  As a developer short on disk space
  I want one view of older projects ranked by what cleanup could reclaim
  So that I can start with the largest wins

  Scenario: Largest saved estimates come first
    Given several older projects with saved cleanup estimates
    When the developer opens the most space filter
    Then the projects are listed from the largest estimate down
    And each estimate names the cleanup scope it represents

  Scenario: Recent projects are left out
    Given a project active within the inactivity threshold
    When the developer opens the most space filter
    Then that project is not listed

  Scenario: Scopes are never added together
    Given an older project with both Clean and Deep clean estimates
    When the developer opens the most space filter
    Then the project shows a single estimate for one scope

  Scenario Outline: Uncertain candidates are labelled
    Given an older project whose estimate is <state>
    When the developer opens the most space filter
    Then the project is labelled as <label>

    Examples:
      | state                         | label   |
      | not yet measured              | unknown |
      | out of date since a change    | changed |
      | blocked by protected contents | blocked |

  Scenario: Opening the filter starts no review
    Given older projects with saved cleanup estimates
    When the developer opens the most space filter
    Then no cleanup review starts
